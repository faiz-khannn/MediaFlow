//! Design system: colour tokens and the shared parts of every screen.
use gpui::{div, prelude::*, px, rgb, AnyView, App, Context, Div, ElementId, SharedString, Stateful, Window};

pub const BG: u32 = 0x111318;
pub const SIDE: u32 = 0x151820;
pub const DEEP: u32 = 0x0e1015;
pub const CARD: u32 = 0x191e27;
pub const GREY: u32 = 0x202632;
pub const HOVER: u32 = 0x272f3d;
pub const ACTIVE: u32 = 0x222938;
pub const LINE: u32 = 0x2b3341;
pub const MUTED: u32 = 0xa0a9b8;
/// Darker than the accent so that white button text stays readable.
pub const BLUE: u32 = 0x5266d6;
pub const CYAN: u32 = 0x8296ff;
pub const GREEN: u32 = 0x42b883;
pub const YELLOW: u32 = 0xe6b45c;
pub const RED: u32 = 0xe36c75;

struct Tip(SharedString);

impl Render for Tip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().max_w(px(520.)).px_2().py_1().rounded_md().bg(rgb(GREY)).border_1().border_color(rgb(LINE))
            .text_size(px(12.)).text_color(rgb(0xe9edf5)).child(self.0.clone())
    }
}

pub fn tip(text: impl Into<SharedString>) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    let text = text.into();
    move |_, cx| cx.new(|_| Tip(text.clone())).into()
}

/// A compact action drawn with a Windows icon glyph, named by its tooltip.
pub fn icon_button(id: impl Into<ElementId>, glyph: &'static str, label: &'static str) -> Stateful<Div> {
    div().id(id).w(px(28.)).h(px(28.)).flex().flex_shrink_0().items_center().justify_center().rounded_md().cursor_pointer()
        .font_family("Segoe MDL2 Assets").text_size(px(13.)).text_color(rgb(MUTED))
        .hover(|s| s.bg(rgb(HOVER)).text_color(rgb(0xffffff)))
        .child(glyph).tooltip(tip(label))
}

/// A status word with its dot, so colour is never the only signal.
pub fn pill(text: &str, color: u32) -> Div {
    div().flex().flex_shrink_0().items_center().gap_2().text_size(px(12.))
        .child(div().w(px(7.)).h(px(7.)).rounded_full().bg(rgb(color)))
        .child(text.to_string())
}

/// Text that stays on one line and ends in an ellipsis.
pub fn one_line(text: String) -> Div {
    div().w_full().overflow_hidden().whitespace_nowrap().text_ellipsis().child(text)
}

pub fn empty_state(title: &'static str, hint: &'static str) -> Div {
    div().flex().flex_col().items_center().gap_1().py_8()
        .child(title)
        .child(div().text_size(px(12.)).text_color(rgb(MUTED)).child(hint))
}
