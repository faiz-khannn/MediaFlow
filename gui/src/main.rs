//! Window for the command-line engine: monitoring, preview and review.
use gpui::{div, prelude::*, px, rgb, size, App, Application, Bounds, Context, FocusHandle, KeyDownEvent, Window, WindowBounds, WindowOptions};
use std::{fs, io::{BufRead, BufReader, Read, Write}, path::{Path, PathBuf}, process::{Child, Command, Stdio}, sync::{Arc, Mutex}, thread, time::{Duration, SystemTime, UNIX_EPOCH}};

const LABELS: [&str; 5] = ["Incoming folder", "Movies folder", "Turkish series folder", "Other series folder", "Waiting time in seconds"];
const DEFAULTS: [&str; 5] = [r"F:\Incoming", r"F:\Download here\mm", r"F:\Download here\tv", r"F:\Download here\mtv", "60"];

fn settings_file() -> PathBuf {
    PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join("MediaFlow").join("settings.txt")
}

fn load_settings() -> Vec<String> {
    let text = fs::read_to_string(settings_file()).unwrap_or_default();
    let lines: Vec<String> = text.lines().map(String::from).collect();
    if lines.len() == 5 { lines } else { DEFAULTS.iter().map(|s| s.to_string()).collect() }
}

fn save_settings(fields: &[String]) -> Result<(), String> {
    let v: Vec<&str> = fields.iter().map(|f| f.trim().trim_matches('"')).collect();
    for i in 0..4 {
        if !Path::new(v[i]).is_absolute() || !Path::new(v[i]).is_dir() { return Err(format!("{}: folder not found", LABELS[i])); }
        // Nested folders could make the watcher move files that are already in a library.
        for j in 0..4 {
            if i != j && Path::new(&v[i].to_lowercase()).starts_with(v[j].to_lowercase()) {
                return Err(format!("{} must not be the same as or inside {}", LABELS[i], LABELS[j]));
            }
        }
    }
    if !v[4].parse::<u64>().map_or(false, |s| (60..=3600).contains(&s)) { return Err("Waiting time must be 60 to 3600".into()); }
    let file = settings_file();
    file.parent().map_or(Ok(()), fs::create_dir_all).and_then(|_| fs::write(&file, v.join("\n"))).map_err(|e| e.to_string())
}

fn edit(text: &mut String, event: &KeyDownEvent, cx: &App) {
    let key = &event.keystroke;
    if key.key == "backspace" {
        text.pop();
    } else if key.modifiers.control && key.key == "v" {
        if let Some(clip) = cx.read_from_clipboard().and_then(|c| c.text()) {
            text.push_str(clip.lines().next().unwrap_or(""));
        }
    } else if let Some(c) = &key.key_char {
        if !c.chars().any(char::is_control) { text.push_str(c); }
    }
}

const ENGINE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../target/debug/mediaflow.exe");

type Log = Arc<Mutex<Vec<String>>>;

#[derive(Clone, Copy, PartialEq)]
enum Mode { Off, Watch, Preview, Review, Undo }

#[derive(Clone, Copy, PartialEq)]
enum Ask { Nothing, Category, YesNo, Text, Password }

struct Dashboard { log: Log, child: Option<Child>, mode: Mode, typed: String, focus: FocusHandle, confirm_undo: bool, settings: Option<Vec<String>>, selected: usize, message: String }

fn collect(source: impl Read + Send + 'static, log: Log) {
    thread::spawn(move || {
        for line in BufReader::new(source).lines().map_while(Result::ok) {
            let mut log = log.lock().unwrap();
            log.push(line);
            if log.len() > 500 { log.remove(0); }
        }
    });
}

impl Dashboard {
    fn say(&self, line: String) { self.log.lock().unwrap().push(line); }

    fn start(&mut self, mode: Mode) {
        self.stop();
        self.log.lock().unwrap().clear();
        self.typed.clear();
        self.confirm_undo = false;
        self.settings = None;
        let mut command = Command::new(ENGINE);
        match mode {
            Mode::Watch => { command.arg("--watch"); }
            Mode::Review => { command.arg("--apply"); }
            Mode::Undo => { command.arg("--undo"); }
            _ => {}
        }
        match command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn() {
            Ok(mut child) => {
                if let Some(out) = child.stdout.take() { collect(out, self.log.clone()); }
                if let Some(err) = child.stderr.take() { collect(err, self.log.clone()); }
                self.child = Some(child);
                self.mode = mode;
            }
            Err(e) => self.say(format!("Cannot start the engine: {e}. Run cargo build in D:\\MediaFlow first.")),
        }
    }

    /// Lists past moves from the engine's records, newest at the top of the list.
    fn history(&mut self) {
        self.stop();
        self.confirm_undo = false;
        self.settings = None;
        let runs_dir = Path::new(&load_settings()[0]).join(".mediaflow").join("runs");
        let mut runs: Vec<PathBuf> = fs::read_dir(runs_dir).into_iter().flatten().flatten().map(|e| e.path()).collect();
        runs.sort();
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis());
        let mut lines = Vec::new();
        for run in runs {
            let Some(stamp) = run.file_stem().and_then(|s| s.to_str()).and_then(|s| s.parse::<u128>().ok()) else { continue };
            let minutes = now.saturating_sub(stamp) / 60_000;
            let age = if minutes < 60 { format!("{minutes} min ago") }
                else if minutes < 2880 { format!("{} h ago", minutes / 60) }
                else { format!("{} days ago", minutes / 1440) };
            let undone = run.extension().map_or(false, |e| e == "undone");
            for line in fs::read_to_string(&run).unwrap_or_default().lines() {
                let Some((from, to)) = line.split_once('\t') else { continue };
                let name = Path::new(from).file_name().unwrap_or_default().to_string_lossy();
                let state = if undone { "undone" } else if Path::new(to).exists() { "moved" } else { "not at destination" };
                lines.push(format!("{age} | {state} | {name} -> {to}"));
            }
        }
        if lines.is_empty() { lines.push("No history yet.".into()); }
        *self.log.lock().unwrap() = lines;
    }

    /// The engine must never keep moving files after the window is gone.
    fn stop(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        self.mode = Mode::Off;
    }

    /// The engine's pending question, read from its last line of output.
    fn question(&self) -> (Ask, String) {
        let last = self.log.lock().unwrap().last().cloned().unwrap_or_default();
        let ask = if self.mode != Mode::Review {
            Ask::Nothing
        } else if last.starts_with("New series '") {
            Ask::Category
        } else if last.ends_with("[y/N]") {
            Ask::YesNo
        } else if last.ends_with("Password (Enter to skip)") {
            Ask::Password
        } else if last.starts_with("Folder name (") || last == "Season number?" {
            Ask::Text
        } else {
            Ask::Nothing
        };
        (ask, last)
    }

    fn answer(&mut self, text: &str) {
        let secret = self.question().0 == Ask::Password;
        self.say(format!("> {}", if secret { "(password)" } else { text }));
        let sent = self.child.as_mut().and_then(|c| c.stdin.as_mut()).map(|i| writeln!(i, "{text}"));
        if !matches!(sent, Some(Ok(()))) { self.say("The answer could not be sent.".into()); }
        self.typed.clear();
    }

    fn key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(fields) = &mut self.settings {
            edit(&mut fields[self.selected], event, cx);
            cx.notify();
            return;
        }
        if !matches!(self.question().0, Ask::Text | Ask::Password) { return; }
        if event.keystroke.key == "enter" {
            let text = self.typed.clone();
            self.answer(&text);
        } else {
            edit(&mut self.typed, event, cx);
        }
        cx.notify();
    }
}

impl Drop for Dashboard {
    fn drop(&mut self) { self.stop(); }
}

fn button(id: &'static str, label: &'static str, color: u32) -> gpui::Stateful<gpui::Div> {
    div().id(id).px_4().py_2().rounded_md().bg(rgb(color)).cursor_pointer().child(label)
}

fn reply(id: &'static str, label: &'static str, text: &'static str, cx: &mut Context<Dashboard>) -> gpui::Stateful<gpui::Div> {
    button(id, label, 0x1f6feb).on_click(cx.listener(move |this, _, _, cx| { this.answer(text); cx.notify(); }))
}

impl Render for Dashboard {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (ask, question) = self.question();
        let status = match self.mode {
            Mode::Off => "Monitoring is off",
            Mode::Watch => "Monitoring the incoming folder",
            Mode::Preview => "Previewing",
            Mode::Review => "Reviewing (monitoring is off)",
            Mode::Undo => "Undoing",
        };
        let lines = self.log.lock().unwrap().clone();

        let mut panel = div().flex().flex_col().gap_2();
        if ask != Ask::Nothing {
            let mut row = div().flex().gap_3().items_center();
            row = match ask {
                Ask::Category => row
                    .child(reply("tr", "Turkish series", "t", cx))
                    .child(reply("other", "Other series", "o", cx))
                    .child(reply("skip", "Skip", "", cx)),
                Ask::YesNo => row.child(reply("yes", "Yes", "y", cx)).child(reply("no", "No", "n", cx)),
                _ => {
                    window.focus(&self.focus);
                    let shown = if ask == Ask::Password { "*".repeat(self.typed.chars().count()) } else { self.typed.clone() };
                    row.child(div().min_w(px(360.)).px_3().py_2().rounded_md().border_1().border_color(rgb(0x4fd1e8)).child(format!("{shown}|")))
                        .child(button("ok", "OK (Enter)", 0x1f6feb).on_click(cx.listener(|this, _, _, cx| {
                            let text = this.typed.clone();
                            this.answer(&text);
                            cx.notify();
                        })))
                }
            };
            panel = panel.p_4().rounded_lg().bg(rgb(0x1d2a3a)).child(question).child(row);
        }

        let body = if let Some(fields) = self.settings.clone() {
            window.focus(&self.focus);
            let mut form = div().flex().flex_col().gap_2();
            for (i, value) in fields.into_iter().enumerate() {
                let active = i == self.selected;
                form = form.child(LABELS[i]).child(
                    div().id(("field", i)).px_3().py_2().rounded_md().border_1()
                        .border_color(rgb(if active { 0x4fd1e8 } else { 0x2d3743 }))
                        .child(if active { format!("{value}|") } else { value })
                        .on_click(cx.listener(move |this, _, _, cx| { this.selected = i; cx.notify(); })),
                );
            }
            let form = form.child(
                div().flex().gap_3().items_center()
                    .child(button("save", "Save", 0x1f6feb).on_click(cx.listener(|this, _, _, cx| {
                        if let Some(fields) = &this.settings {
                            this.message = match save_settings(fields) { Ok(()) => "Saved.".into(), Err(e) => e };
                        }
                        cx.notify();
                    })))
                    .child(self.message.clone()),
            );
            // Scrolls when the window is too short for every field.
            div().id("form").flex_1().min_h_0().overflow_y_scroll().child(form).into_any_element()
        } else {
            div().id("log").flex_1().min_h_0().overflow_y_scroll().p_3().rounded_lg().bg(rgb(0x1a212b)).text_sm()
                .children(lines.into_iter().rev().map(|line| div().py_1().child(line)))
                .into_any_element()
        };

        div()
            .track_focus(&self.focus).on_key_down(cx.listener(Self::key))
            .size_full().flex().flex_col().gap_4().p_6()
            .bg(rgb(0x11161d)).text_color(rgb(0xe6edf3))
            .child(div().text_xl().child("MediaFlow"))
            .child(div().text_color(rgb(0x4fd1e8)).child(status))
            .child(
                div().flex().flex_wrap().gap_3()
                    .child(button("watch", if self.mode == Mode::Watch { "Stop monitoring" } else { "Start monitoring" }, 0x1f6feb)
                        .on_click(cx.listener(|this, _, _, cx| {
                            if this.mode == Mode::Watch { this.stop(); } else { this.start(Mode::Watch); }
                            cx.notify();
                        })))
                    .child(button("preview", "Preview", 0x2d3743)
                        .on_click(cx.listener(|this, _, _, cx| { this.start(Mode::Preview); cx.notify(); })))
                    .child(button("review", "Review and move", 0x2d3743)
                        .on_click(cx.listener(|this, _, _, cx| { this.start(Mode::Review); cx.notify(); })))
                    .child(button("history", "History", 0x2d3743)
                        .on_click(cx.listener(|this, _, _, cx| { this.history(); cx.notify(); })))
                    .child(button("undo", if self.confirm_undo { "Click again to undo" } else { "Undo last run" }, if self.confirm_undo { 0xb62324 } else { 0x2d3743 })
                        .on_click(cx.listener(|this, _, _, cx| {
                            if this.confirm_undo { this.start(Mode::Undo); } else { this.history(); this.confirm_undo = true; }
                            cx.notify();
                        })))
                    .child(button("settings", "Settings", 0x2d3743)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.stop();
                            this.confirm_undo = false;
                            this.settings = Some(load_settings());
                            this.selected = 0;
                            this.message.clear();
                            cx.notify();
                        }))),
            )
            .child(panel)
            .child(body)
    }
}

fn main() {
    Application::new().run(|cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(900.), px(700.)), cx);
        let options = WindowOptions { window_bounds: Some(WindowBounds::Windowed(bounds)), ..Default::default() };
        cx.open_window(options, |_, cx| {
            cx.new(|cx: &mut Context<Dashboard>| {
                // Redraw regularly and notice when the engine exits.
                cx.spawn(async move |this, cx| loop {
                    cx.background_executor().timer(Duration::from_millis(300)).await;
                    let alive = this.update(cx, |this, cx| {
                        if this.child.as_mut().map_or(false, |c| !matches!(c.try_wait(), Ok(None))) {
                            this.child = None;
                            this.mode = Mode::Off;
                            this.say("Finished.".into());
                        }
                        cx.notify();
                    });
                    if alive.is_err() { break; }
                })
                .detach();
                cx.on_app_quit(|this, _| { this.stop(); async {} }).detach();
                Dashboard { log: Log::default(), child: None, mode: Mode::Off, typed: String::new(), focus: cx.focus_handle(), confirm_undo: false, settings: None, selected: 0, message: String::new() }
            })
        })
        .expect("cannot open the window");
        cx.on_window_closed(|cx| if cx.windows().is_empty() { cx.quit() }).detach();
        cx.activate(true);
    });
}
