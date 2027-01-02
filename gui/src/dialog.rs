//! "Are you sure?" before an action that forgets or stops something.
use super::{kit::*, Dashboard};
use gpui::{div, prelude::*, px, rgb, rgba, Context, Div};
use std::path::PathBuf;

/// What is waiting for a yes. Items are named, so a refreshed list cannot shift the target.
pub enum Confirm { Cancel(String), Forget(String), Category(PathBuf) }

impl Dashboard {
    fn confirmed(&mut self) {
        match self.confirm.take() {
            Some(Confirm::Cancel(path)) => {
                if let Some(i) = self.queue.iter().position(|(_, p, _)| *p == path) { self.queue_action("--cancel", i); }
            }
            Some(Confirm::Forget(name)) => {
                if let Some(i) = self.names.iter().position(|(n, _)| *n == name) { self.forget(i); }
            }
            Some(Confirm::Category(folder)) => {
                if let Some(i) = self.categories.iter().position(|(_, p)| *p == folder) { self.remove_category(i); }
            }
            None => {}
        }
    }

    pub(super) fn dialog(&self, cx: &mut Context<Self>) -> Option<Div> {
        let (title, detail) = match self.confirm.as_ref()? {
            Confirm::Cancel(path) => ("Cancel this file?", format!("{path}\nMonitoring will leave it in Incoming. Nothing is deleted.")),
            Confirm::Forget(name) => ("Forget this name?", format!("{name}\nMediaFlow will ask about it again. No files change.")),
            Confirm::Category(folder) => ("Remove this folder?", format!("{}\nIts files stay where they are.", folder.display())),
        };
        let button = |id: &'static str, label: &'static str, color: u32| div().id(id).h(px(32.)).px_4().flex().items_center()
            .rounded_md().bg(rgb(color)).cursor_pointer().text_size(px(13.)).hover(|s| s.opacity(0.85)).child(label);
        Some(div().absolute().top_0().left_0().size_full().flex().items_center().justify_center().bg(rgba(0x000000b0)).occlude()
            .child(div().w(px(440.)).flex().flex_col().gap_3().p_5().rounded_lg().bg(rgb(CARD)).border_1().border_color(rgb(LINE))
                .child(div().child(title))
                .child(div().text_size(px(12.)).text_color(rgb(MUTED)).child(detail))
                .child(div().flex().justify_end().gap_2()
                    .child(button("confirm-no", "Keep", GREY)
                        .on_click(cx.listener(|this, _, _, cx| { this.confirm = None; cx.notify(); })))
                    .child(button("confirm-yes", "Yes, continue", 0xb5424b)
                        .on_click(cx.listener(|this, _, _, cx| { this.confirmed(); cx.notify(); }))))))
    }
}
