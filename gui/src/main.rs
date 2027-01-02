#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! Window state and engine control. Drawing is in ui.rs.
mod data;
mod dialog;
mod emby;
mod feed;
mod kit;
mod progress;
mod records;
mod review;
mod system;
mod textbox;
mod update;
mod ui;
use data::{load_history, load_settings, save_settings, scan, Library};
use gpui::{prelude::*, px, size, App, Application, Bounds, Context, FocusHandle, KeyDownEvent, Window, WindowBounds, WindowOptions};
use std::{io::{BufRead, BufReader, Read, Write}, process::{Child, Command, Stdio}, sync::{atomic::{AtomicBool, Ordering}, Arc, Mutex}, thread, time::{Duration, Instant}};
use tray_icon::{menu::MenuEvent, MouseButton, MouseButtonState, TrayIcon, TrayIconEvent};

/// Installed: the engine sits next to this program. Development: the root project's build folder.
fn engine() -> std::path::PathBuf {
    let beside = std::env::current_exe().ok().map(|p| p.with_file_name("mediaflow-engine.exe"));
    beside.filter(|p| p.is_file()).unwrap_or_else(|| {
        let build = if cfg!(debug_assertions) { "debug" } else { "release" };
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target").join(build).join("mediaflow.exe")
    })
}

type Log = Arc<Mutex<Vec<String>>>;

#[derive(Clone, Copy, PartialEq)]
enum Mode { Off, Watch, Preview, Review, Undo }

#[derive(Clone, Copy, PartialEq)]
enum Ask { Nothing, Category, YesNo, Text, Password }

#[derive(Clone, Copy, PartialEq)]
enum Page { Home, Activity, Queue, History, Libraries, Settings, Setup }

struct Dashboard {
    page: Page, log: Log, child: Option<Child>, mode: Mode, typed: String, focus: FocusHandle, confirm_undo: bool,
    fields: Vec<String>, selected: usize, message: String, history: Vec<String>, library: Library, names: Vec<(String, String)>, queue: Vec<(String, String, String)>,
    moved: Arc<AtomicBool>, refresh_at: Option<Instant>, emby_status: emby::Status,
    folder: String, choice: Option<usize>, card_file: String, pending: Option<String>,
    cursor: usize,
    tools: (bool, bool),
    searched: Arc<Mutex<Vec<String>>>,
    query: String, problems: Vec<String>, expanded: Option<(std::path::PathBuf, Vec<String>)>,
    categories: Vec<(bool, std::path::PathBuf)>,
    update: update::Status,
    only: Option<String>, resume: bool,
    queue_filter: usize,
    settings_tab: usize,
    lib_filter: usize, lib_sort: bool, setup_step: usize,
    hist_filter: usize, toast: Option<(String, Instant)>, last_message: String,
    confirm: Option<dialog::Confirm>,
    opts: system::Options, alerts: Arc<AtomicBool>, tray: Option<TrayIcon>, hwnd: isize, autostart: bool, start_hidden: bool,
}

/// `alerts` is set for the monitoring run only; the flag follows the notification switch.
fn collect(source: impl Read + Send + 'static, log: Log, alerts: Option<Arc<AtomicBool>>, moved: Arc<AtomicBool>) {
    thread::spawn(move || {
        for line in BufReader::new(source).lines().map_while(Result::ok) {
            if alerts.as_ref().map_or(false, |a| a.load(Ordering::Relaxed)) {
                if let Some(record) = records::parse(&line) { system::notify(&record.notice()); }
            }
            if matches!(records::parse(&line), Some(records::Record::Moved { .. }))
                || (line.starts_with("restored ") && !line.starts_with("restored 0")) {
                moved.store(true, Ordering::Relaxed);
            }
            data::write_log(&line);
            let mut log = log.lock().unwrap();
            log.push(line);
            if log.len() > 500 { log.remove(0); }
        }
    });
}

impl Dashboard {
    fn say(&self, line: String) { self.log.lock().unwrap().push(line); }

    /// Changing screens only reads folders. It never starts or stops the engine.
    fn goto(&mut self, page: Page) {
        self.page = page;
        self.confirm_undo = false;
        self.confirm = None;
        self.message.clear();
        self.cursor = usize::MAX;
        self.expanded = None;
        self.query.clear();
        self.categories = data::load_categories();
        if matches!(page, Page::Settings | Page::Setup) {
            if page == Page::Setup { self.tools = data::tools(); }
            self.fields = load_settings();
            let (url, key) = emby::load();
            self.fields.extend([url, key, emby::read_key("TMDb")]);
            self.selected = 0;
            self.settings_tab = 1;
            if page == Page::Setup { self.selected = usize::MAX; self.setup_step = 0; }
            self.tools = data::tools();
            self.cursor = usize::MAX;
            self.emby_status.lock().unwrap().clear();
        }
        self.refresh();
    }

    fn engine_output(args: &[&str]) -> String {
        let out = engine_command().args(args).output();
        out.map_or(String::new(), |o| String::from_utf8_lossy(&o.stdout).into_owned())
    }

    fn forget(&mut self, index: usize) {
        if let Some((name, _)) = self.names.get(index) { Self::engine_output(&["--forget", name]); }
        self.refresh();
    }

    /// Pause, cancel or retry one waiting file. The file itself is never touched.
    fn queue_action(&mut self, command: &str, index: usize) {
        if let Some((_, path, _)) = self.queue.get(index) { Self::engine_output(&[command, path]); }
        self.refresh();
    }

    fn refresh(&mut self) {
        if matches!(self.page, Page::Queue | Page::Home) {
            // (status, path, detail)
            self.queue = Self::engine_output(&["--queue"]).lines().filter_map(|l| {
                let mut part = l.split('\t');
                Some((part.next()?.to_string(), part.next()?.to_string(), part.next().unwrap_or("").to_string()))
            }).collect();
        }
        if self.page == Page::Libraries {
            self.names = Self::engine_output(&["--names"]).lines()
                .filter_map(|l| l.split_once('\t').map(|(n, f)| (n.to_string(), f.to_string()))).collect();
        }
        if matches!(self.page, Page::Home | Page::History) { self.history = load_history(); self.problems = data::load_problems(); }
        if matches!(self.page, Page::Home | Page::Libraries) { self.library = scan(&load_settings()); }
    }

    fn start(&mut self, mode: Mode) {
        // A review pauses monitoring, so remember to turn it back on.
        self.resume = mode == Mode::Review && self.mode == Mode::Watch;
        self.stop();
        self.log.lock().unwrap().clear();
        self.typed.clear();
        self.card_file.clear();
        self.pending = None;
        let mut command = engine_command();
        command.env("MEDIAFLOW_EVENTS", "1");
        match mode {
            Mode::Watch => { command.arg("--watch"); }
            Mode::Review => {
                command.arg("--apply");
                if let Some(path) = self.only.take() { command.arg("--only").arg(path); }
            }
            Mode::Undo => { command.arg("--undo"); }
            _ => {}
        }
        match system::hidden(&mut command).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn() {
            Ok(mut child) => {
                let alerts = (mode == Mode::Watch).then(|| self.alerts.clone());
                if let Some(out) = child.stdout.take() { collect(out, self.log.clone(), alerts, self.moved.clone()); }
                if let Some(err) = child.stderr.take() { collect(err, self.log.clone(), None, self.moved.clone()); }
                self.child = Some(child);
                self.mode = mode;
            }
            Err(e) => self.say(format!("Cannot start the engine: {e}. Run cargo build --release in D:\\MediaFlow first.")),
        }
    }

    /// The engine must never keep moving files after the app has exited.
    fn stop(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        self.mode = Mode::Off;
    }

    fn toggle_watch(&mut self) {
        if self.mode == Mode::Watch { self.stop(); } else { self.start(Mode::Watch); }
    }

    fn save(&mut self) {
        self.message = match save_settings(&self.fields[..5]) {
            Ok(()) if self.mode == Mode::Watch => { self.start(Mode::Watch); "Saved. Monitoring restarted.".into() }
            Ok(()) => "Saved.".into(),
            Err(e) => e,
        };
    }

    fn save_emby(&mut self, test: bool) {
        self.message = match emby::save(&self.fields[5], &self.fields[6]) { Ok(()) => "Emby settings saved.".into(), Err(e) => e };
        let tmdb = self.fields[7].trim();
        if !tmdb.chars().all(|c| c.is_ascii_alphanumeric()) || !emby::write_key("TMDb", tmdb) {
            self.message = "The TMDb key could not be saved.".into();
        }
        self.emby_status.lock().unwrap().clear();
        if test && self.message.ends_with("saved.") { emby::test(self.emby_status.clone()); }
    }

    /// Asks Emby to scan once moves have settled, or as soon as the engine exits.
    fn emby_tick(&mut self) {
        if self.moved.swap(false, Ordering::Relaxed) { self.refresh_at = Some(Instant::now() + Duration::from_secs(30)); self.refresh(); self.toast = Some(("Files updated".into(), Instant::now())); }
        if self.refresh_at.map_or(false, |t| Instant::now() >= t || self.child.is_none()) {
            self.refresh_at = None;
            emby::refresh(self.emby_status.clone());
        }
    }

    /// The engine's pending question. It announces the kind of answer with an "@ask" line.
    fn question(&self) -> (Ask, String) {
        let log = self.log.lock().unwrap();
        let kind = log.last().and_then(|l| l.strip_prefix("@ask ")).filter(|_| self.mode == Mode::Review);
        let ask = match kind {
            Some("category") => Ask::Category,
            Some("yesno") => Ask::YesNo,
            Some("password") => Ask::Password,
            Some(_) => Ask::Text,
            None => Ask::Nothing,
        };
        let text = log.len().checked_sub(2).and_then(|i| log.get(i)).cloned().unwrap_or_default();
        (ask, text.replace(" [y/N]", "").replace(". [t]urkish, [o]ther, Enter to skip", ". Which kind is it?"))
    }

    fn answer(&mut self, text: &str) {
        let secret = self.question().0 == Ask::Password;
        self.say(format!("> {}", if secret { "(password)" } else { text }));
        let sent = self.child.as_mut().and_then(|c| c.stdin.as_mut()).map(|i| writeln!(i, "{text}"));
        if !matches!(sent, Some(Ok(()))) { self.say("The answer could not be sent.".into()); }
        self.typed.clear();
    }

    fn key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        if matches!(self.page, Page::Settings | Page::Setup) {
            if let Some(field) = self.fields.get_mut(self.selected) { edit(field, &mut self.cursor, event, cx); }
        } else if matches!(self.page, Page::History | Page::Libraries) {
            edit(&mut self.query, &mut self.cursor, event, cx);
        } else if self.page == Page::Activity && self.question().0 == Ask::Category {
            edit(&mut self.folder, &mut self.cursor, event, cx);
        } else if self.page == Page::Activity && matches!(self.question().0, Ask::Text | Ask::Password) {
            if event.keystroke.key == "enter" {
                let text = self.typed.clone();
                self.answer(&text);
            } else {
                edit(&mut self.typed, &mut self.cursor, event, cx);
            }
        }
        cx.notify();
    }

    /// Opens the Windows folder dialog and puts the choice into a settings field.
    fn browse(&mut self, index: usize, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let Some(folder) = rfd::AsyncFileDialog::new().pick_folder().await else { return };
            let _ = this.update(cx, |this, cx| {
                if matches!(this.page, Page::Settings | Page::Setup) {
                    if let Some(field) = this.fields.get_mut(index) { *field = folder.path().display().to_string(); this.cursor = usize::MAX; }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Points a remembered series name at a different series folder.
    fn change_folder(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some((name, _)) = self.names.get(index).cloned() else { return };
        cx.spawn(async move |this, cx| {
            let Some(folder) = rfd::AsyncFileDialog::new().pick_folder().await else { return };
            let path = folder.path().display().to_string();
            let _ = this.update(cx, |this, cx| {
                let saved = !Self::engine_output(&["--remember", &name, &path]).is_empty();
                this.refresh();
                this.message = if saved { "Saved.".into() } else { "Pick a folder directly inside the Turkish or Other series folder.".into() };
                cx.notify();
            });
        })
        .detach();
    }

    /// Shows or hides one series' episodes. Reading only.
    fn toggle_series(&mut self, folder: std::path::PathBuf) {
        let open = self.expanded.as_ref().map_or(false, |(f, _)| *f == folder);
        self.expanded = if open { None } else { let list = data::episodes(&folder); Some((folder, list)) };
    }

    fn rebuild_index(&mut self) {
        let result = Self::engine_output(&["--index"]);
        self.refresh();
        self.message = if result.is_empty() { "Could not rebuild: check that all folders are available.".into() } else { result.trim().to_string() };
    }

    /// Adds an extra series category or movie folder chosen in the folder dialog.
    fn add_category(&mut self, series: bool, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let Some(folder) = rfd::AsyncFileDialog::new().pick_folder().await else { return };
            let path = folder.path().to_path_buf();
            let _ = this.update(cx, |this, cx| {
                let added = data::add_category(series, path);
                this.categories_changed(added);
                cx.notify();
            });
        })
        .detach();
    }

    /// Forgets a category. The folder and its files are not touched.
    fn remove_category(&mut self, index: usize) {
        if index >= self.categories.len() { return; }
        let mut all = self.categories.clone();
        all.remove(index);
        self.categories_changed(data::save_categories(&all));
    }

    fn categories_changed(&mut self, result: Result<(), String>) {
        self.categories = data::load_categories();
        let ok = result.is_ok();
        self.message = result.map_or_else(|e| e, |_| "Saved.".into());
        // The watcher reads categories when it starts.
        if ok && self.mode == Mode::Watch { self.start(Mode::Watch); }
    }

    /// Opens the review for one waiting file.
    fn review_one(&mut self, path: String) {
        self.goto(Page::Activity);
        self.only = Some(path);
        self.start(Mode::Review);
    }

    /// Restarts monitoring after a review, keeping the messages on screen.
    fn resume_watch(&mut self) {
        let earlier = self.log.lock().unwrap().clone();
        self.start(Mode::Watch);
        self.log.lock().unwrap().splice(0..0, earlier);
    }

    /// Short notices in the header that clear themselves after a few seconds.
    fn toast_tick(&mut self) {
        if self.message != self.last_message {
            self.last_message = self.message.clone();
            if !self.message.is_empty() { self.toast = Some((self.message.clone(), Instant::now())); }
        }
        if self.toast.as_ref().map_or(false, |(_, t)| t.elapsed() > Duration::from_secs(4)) { self.toast = None; }
    }

    fn create_incoming(&mut self) {
        let folder = std::path::PathBuf::from(self.fields.first().cloned().unwrap_or_default());
        self.message = if !folder.is_absolute() { "Enter a full folder path first.".into() }
            else { std::fs::create_dir_all(&folder).map_or_else(|e| e.to_string(), |_| "Incoming folder is ready.".into()) };
    }

    fn finish_setup(&mut self) {
        match save_settings(&self.fields[..5]) {
            Ok(()) => { self.goto(Page::Activity); self.start(Mode::Preview); }
            Err(e) => self.message = e,
        }
    }

    fn toggle_tray(&mut self) {
        self.opts.tray = !self.opts.tray;
        self.tray = if self.opts.tray { system::tray() } else { None };
        self.opts.save();
    }

    fn toggle_notify(&mut self) {
        self.opts.notify = !self.opts.notify;
        self.alerts.store(self.opts.notify, Ordering::Relaxed);
        self.opts.save();
    }

    fn toggle_rename(&mut self) {
        self.opts.rename = !self.opts.rename;
        self.opts.save();
    }

    fn toggle_log(&mut self) {
        self.opts.log_all = !self.opts.log_all;
        data::LOG_ALL.store(self.opts.log_all, Ordering::Relaxed);
        self.opts.save();
    }

    /// How confident a suggestion must be before it is selected for you.
    fn cycle_sure(&mut self) {
        self.opts.sure = match self.opts.sure { 50 => 80, 80 => 95, 95 => 101, _ => 50 };
        self.opts.save();
    }

    fn toggle_autostart(&mut self) {
        system::set_autostart(!self.autostart);
        self.autostart = system::autostart();
    }

    fn tray_events(&mut self, cx: &mut Context<Self>) {
        while let Ok(event) = TrayIconEvent::receiver().try_recv() {
            if matches!(event, TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. }) {
                system::show(self.hwnd, true);
            }
        }
        while let Ok(event) = MenuEvent::receiver().try_recv() {
            match event.id.0.as_str() {
                "open" => system::show(self.hwnd, true),
                "watch" => self.toggle_watch(),
                "exit" => { self.stop(); cx.quit(); }
                _ => {}
            }
        }
    }
}

/// The engine, with the TMDb key from Windows Credential Manager if one is saved.
fn engine_command() -> Command {
    let mut command = Command::new(engine());
    system::hidden(&mut command);
    let key = emby::read_key("TMDb");
    if !key.is_empty() { command.env("TMDB_API_KEY", key); }
    command
}

fn edit(text: &mut String, cursor: &mut usize, event: &KeyDownEvent, cx: &App) {
    let key = &event.keystroke;
    let clipboard = cx.read_from_clipboard().and_then(|c| c.text());
    textbox::edit(text, cursor, &key.key, key.key_char.as_deref(), key.modifiers.control, clipboard);
}

impl Drop for Dashboard {
    fn drop(&mut self) { self.stop(); }
}

fn main() {
    if !system::single_instance() { return; }
    Application::new().run(|cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(1000.), px(700.)), cx);
        let options = WindowOptions { window_bounds: Some(WindowBounds::Windowed(bounds)), ..Default::default() };
        cx.open_window(options, |window, cx| {
            let hwnd = system::hwnd(window);
            system::dark_titlebar(hwnd);
            let view = cx.new(|cx: &mut Context<Dashboard>| {
                cx.spawn(async move |this, cx| loop {
                    cx.background_executor().timer(Duration::from_millis(300)).await;
                    let alive = this.update(cx, |this, cx| {
                        this.tray_events(cx);
                        this.emby_tick();
                        this.toast_tick();
                        // A verified installer is waiting: stop the engine, start it and leave.
                        let ready = match &*this.update.lock().unwrap() { update::Update::Ready(file) => Some(file.clone()), _ => None };
                        if let Some(installer) = ready {
                            *this.update.lock().unwrap() = update::Update::Idle;
                            this.stop();
                            update::install(&installer);
                            cx.quit();
                        }
                        this.review_tick();
                        // Hidden after the first frame, so the window keeps its normal size.
                        if std::mem::take(&mut this.start_hidden) {
                            if this.tray.is_some() { system::show(this.hwnd, false); }
                            this.start(Mode::Watch);
                        }
                        if this.child.as_mut().map_or(false, |c| !matches!(c.try_wait(), Ok(None))) {
                            this.child = None;
                            this.mode = Mode::Off;
                            this.say("Finished.".into());
                            if std::mem::take(&mut this.resume) { this.resume_watch(); }
                            this.refresh();
                        }
                        cx.notify();
                    });
                    if alive.is_err() { break; }
                })
                .detach();
                cx.on_app_quit(|this, _| { this.stop(); async {} }).detach();
                let opts = system::Options::load();
                data::LOG_ALL.store(opts.log_all, Ordering::Relaxed);
                let mut this = Dashboard {
                    page: Page::Home, log: Log::default(), child: None, mode: Mode::Off, typed: String::new(),
                    focus: cx.focus_handle(), confirm_undo: false, fields: Vec::new(), selected: 0, message: String::new(),
                    history: Vec::new(), library: Library::default(), names: Vec::new(), queue: Vec::new(),
                    moved: Arc::default(), refresh_at: None, emby_status: Arc::default(),
                    folder: String::new(), choice: None, card_file: String::new(), pending: None,
                    cursor: 0,
                    tools: (false, false),
                    searched: Arc::default(),
                    query: String::new(), problems: Vec::new(), expanded: None,
                    categories: Vec::new(),
                    update: Arc::default(),
                    only: None, resume: false,
                    queue_filter: 0,
                    settings_tab: 1,
                    lib_filter: 0, lib_sort: false, setup_step: 0,
                    hist_filter: 0, toast: None, last_message: String::new(),
                    confirm: None,
                    opts, alerts: Arc::new(AtomicBool::new(opts.notify)), tray: if opts.tray { system::tray() } else { None },
                    hwnd, autostart: system::autostart(), start_hidden: std::env::args().any(|a| a == "--tray"),
                };
                this.refresh();
                // Only looks. Installing always needs a click.
                update::check(this.update.clone());
                // First run: show setup and start nothing by itself.
                if data::first_run() {
                    this.goto(Page::Setup);
                    this.start_hidden = false;
                }
                this
            });
            // With the tray icon on, the close button hides the window instead of quitting.
            let weak = view.downgrade();
            window.on_window_should_close(cx, move |_, cx| {
                weak.update(cx, |this, _| {
                    let keep = this.tray.is_some();
                    if keep { system::show(this.hwnd, false); }
                    !keep
                })
                .unwrap_or(true)
            });
            view
        })
        .expect("cannot open the window");
        cx.on_window_closed(|cx| if cx.windows().is_empty() { cx.quit() }).detach();
        cx.activate(true);
    });
}
