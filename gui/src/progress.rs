//! The step-by-step panel shown while the engine works on a file.
use super::{kit::*, Dashboard};
use gpui::{div, prelude::*, px, rgb, Animation, AnimationExt, Div};
use std::time::Duration;

const STEPS: [&str; 4] = ["Checking", "Looking up", "Your decision", "Moving"];

/// `waiting` means the engine has asked a question and the person is next.
pub fn panel(step: usize, text: &str, waiting: bool) -> Div {
    let current = if waiting { 2 } else { step.min(3) };
    let mut bar = div().flex().gap_2();
    for (i, name) in STEPS.iter().enumerate() {
        let track = div().h(px(6.)).w_full().rounded_full()
            .bg(rgb(if i < current { GREEN } else if i == current { CYAN } else { LINE }));
        // The running step pulses. A step waiting for you stays still.
        let track = if i == current && !waiting {
            track.with_animation("pulse", Animation::new(Duration::from_millis(1100)).repeat(),
                |el, t| el.opacity(0.35 + 0.65 * (1.0 - (2.0 * t - 1.0).abs()))).into_any_element()
        } else {
            track.into_any_element()
        };
        bar = bar.child(div().flex_1().flex().flex_col().gap_1().child(track)
            .child(div().text_size(px(11.)).text_color(rgb(if i == current { 0xffffff } else { MUTED })).child(*name)));
    }
    let message = if waiting { "Your turn: answer below to continue.".to_string() } else { format!("{text}...") };
    div().flex().flex_col().gap_3().p_4().rounded_lg().bg(rgb(CARD)).border_1()
        .border_color(rgb(if waiting { YELLOW } else { LINE }))
        .child(div().text_size(px(13.)).child(message))
        .child(bar)
}

impl Dashboard {
    /// The latest "@stage" line from the engine.
    pub(super) fn stage(&self) -> (usize, String) {
        self.log.lock().unwrap().iter().rev().find_map(|line| {
            let (step, text) = line.strip_prefix("@stage\t")?.split_once('\t')?;
            Some((step.parse().ok()?, text.to_string()))
        }).unwrap_or((0, "Starting".to_string()))
    }
}
