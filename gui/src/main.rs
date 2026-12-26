//! First window: runs the command-line engine and shows its output.
use gpui::{div, prelude::*, px, rgb, size, App, Application, Bounds, Context, Window, WindowBounds, WindowOptions};
use std::{io::{BufRead, BufReader, Read}, process::{Child, Command, Stdio}, sync::{Arc, Mutex}, thread, time::Duration};

const ENGINE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../target/debug/mediaflow.exe");

type Log = Arc<Mutex<Vec<String>>>;

struct Dashboard { log: Log, child: Option<Child>, watching: bool }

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
    fn start(&mut self, watching: bool) {
        self.stop();
        self.log.lock().unwrap().clear();
        let mut command = Command::new(ENGINE);
        if watching { command.arg("--watch"); }
        match command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn() {
            Ok(mut child) => {
                if let Some(out) = child.stdout.take() { collect(out, self.log.clone()); }
                if let Some(err) = child.stderr.take() { collect(err, self.log.clone()); }
                self.child = Some(child);
                self.watching = watching;
            }
            Err(e) => self.log.lock().unwrap().push(format!("Cannot start the engine: {e}. Run cargo build in D:\\MediaFlow first.")),
        }
    }

    /// The engine must never keep moving files after the window is gone.
    fn stop(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        self.watching = false;
    }
}

impl Drop for Dashboard {
    fn drop(&mut self) { self.stop(); }
}

fn button(id: &'static str, label: &'static str, color: u32) -> gpui::Stateful<gpui::Div> {
    div().id(id).px_4().py_2().rounded_md().bg(rgb(color)).cursor_pointer().child(label)
}

impl Render for Dashboard {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let status = if self.watching { "Monitoring F:\\Incoming" } else { "Monitoring is off" };
        let lines = self.log.lock().unwrap().clone();
        div()
            .size_full().flex().flex_col().gap_4().p_6()
            .bg(rgb(0x11161d)).text_color(rgb(0xe6edf3))
            .child(div().text_xl().child("MediaFlow"))
            .child(div().text_color(rgb(0x4fd1e8)).child(status))
            .child(
                div().flex().gap_3()
                    .child(button("watch", if self.watching { "Stop monitoring" } else { "Start monitoring" }, 0x1f6feb)
                        .on_click(cx.listener(|this, _, _, cx| {
                            if this.watching { this.stop(); } else { this.start(true); }
                            cx.notify();
                        })))
                    .child(button("preview", "Preview (stops monitoring)", 0x2d3743)
                        .on_click(cx.listener(|this, _, _, cx| { this.start(false); cx.notify(); }))),
            )
            .child(
                div().id("log").flex_1().overflow_y_scroll().p_3().rounded_lg().bg(rgb(0x1a212b)).text_sm()
                    .children(lines.into_iter().rev().map(|line| div().py_1().child(line))),
            )
    }
}

fn main() {
    Application::new().run(|cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(900.), px(600.)), cx);
        let options = WindowOptions { window_bounds: Some(WindowBounds::Windowed(bounds)), ..Default::default() };
        cx.open_window(options, |_, cx| {
            cx.new(|cx: &mut Context<Dashboard>| {
                // Redraw twice a second and notice when the engine exits.
                cx.spawn(async move |this, cx| loop {
                    cx.background_executor().timer(Duration::from_millis(500)).await;
                    let alive = this.update(cx, |this, cx| {
                        if this.child.as_mut().map_or(false, |c| !matches!(c.try_wait(), Ok(None))) {
                            this.child = None;
                            this.watching = false;
                        }
                        cx.notify();
                    });
                    if alive.is_err() { break; }
                })
                .detach();
                cx.on_app_quit(|this, _| { this.stop(); async {} }).detach();
                Dashboard { log: Log::default(), child: None, watching: false }
            })
        })
        .expect("cannot open the window");
        cx.on_window_closed(|cx| if cx.windows().is_empty() { cx.quit() }).detach();
        cx.activate(true);
    });
}
