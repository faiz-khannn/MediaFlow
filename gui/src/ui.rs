//! Sidebar and screens.
use super::{data::LABELS, records, textbox, update::{self, Update}, review::Card, Ask, Dashboard, Mode, Page};
use gpui::{div, img, prelude::*, px, relative, rgb, Animation, AnimationExt, AnyElement, Context, Div, FontWeight, Stateful, Window};
use std::time::Duration;

use super::kit::{self, *};
use super::feed;
use super::progress;
use super::dialog::Confirm;

type Cx<'a> = Context<'a, Dashboard>;

fn button(id: &'static str, label: &'static str, color: u32, cx: &mut Cx, action: impl Fn(&mut Dashboard) + 'static) -> Stateful<Div> {
    div().id(id).h(px(32.)).px_3().flex().items_center().justify_center().rounded_md().bg(rgb(color)).border_1()
        .border_color(rgb(if color == GREY { 0x363b47 } else { color })).cursor_pointer().text_size(px(13.)).font_weight(FontWeight::MEDIUM)
        .hover(|s| s.opacity(0.85)).child(label)
        .on_click(cx.listener(move |this, _, _, cx| { action(this); cx.notify(); }))
}

/// A labelled on/off switch.
fn switch(id: &'static str, label: &'static str, detail: &'static str, on: bool, cx: &mut Cx, action: impl Fn(&mut Dashboard) + 'static) -> Stateful<Div> {
    let knob = div().w(px(16.)).h(px(16.)).rounded_full().bg(rgb(0xffffff));
    let track = div().w(px(36.)).h(px(20.)).p(px(2.)).flex().flex_shrink_0().rounded_full().bg(rgb(if on { BLUE } else { 0x3a3f4b }));
    let track = if on { track.justify_end() } else { track.justify_start() };
    div().id(id).flex().items_center().gap_4().py_2().rounded_md().cursor_pointer()
        .hover(|s| s.bg(rgb(HOVER)))
        .child(div().flex_1().min_w_0().flex().flex_col().child(label).child(div().text_size(px(12.)).text_color(rgb(MUTED)).child(detail)))
        .child(track.child(knob))
        .on_click(cx.listener(move |this, _, _, cx| { action(this); cx.notify(); }))
}

fn card(title: &'static str, value: String) -> Div {
    div().flex().flex_col().p_4().gap_1().min_w(px(160.)).rounded_lg().bg(rgb(CARD)).border_1().border_color(rgb(LINE))
        .child(div().text_size(px(12.)).text_color(rgb(MUTED)).child(title))
        .child(div().text_2xl().font_weight(FontWeight::BOLD).child(value))
}

/// Plain wording for the engine's labels. Other lines pass through unchanged.
fn plain(line: String) -> String {
    if line == "MOVED" { return "Moved".into(); }
    for (tag, words) in [("WOULD MOVE  ", "Ready to move: "), ("REVIEW      ", "Needs you: "), ("FAILED      ", "Problem: "),
        ("WAITING     ", "Waiting: "), ("ARCHIVE     ", "Archive: "), ("MATCH       ", "Online match: "), ("SUGGESTION  ", "Suggestion: "),
        ("NOTE        ", "Note: "), ("IGNORED     ", "Skipped: "), ("PARTLY DONE ", "Partly finished: "), ("DONE        ", "Finished: ")] {
        if let Some(rest) = line.strip_prefix(tag) { return format!("{words}{rest}"); }
    }
    line
}

fn rows(lines: Vec<String>, empty: &'static str) -> Div {
    let list = div().p_1().rounded_lg().bg(rgb(CARD)).border_1().border_color(rgb(LINE)).text_size(px(13.));
    if lines.is_empty() { return list.p_4().text_color(rgb(MUTED)).child(empty); }
    list.children(lines.into_iter().filter(|l| !l.starts_with('@')).map(|line| {
        // The dot shows the outcome at a glance.
        let dot = if line.starts_with("FAILED") { RED }
            else if line.starts_with("REVIEW") || line.starts_with("WAITING") { YELLOW }
            else if line == "MOVED" || line.starts_with("DONE") || line.contains("| moved |") { GREEN }
            else { GREY };
        div().flex().gap_3().items_center().px_2().py_2().rounded_md().hover(|s| s.bg(rgb(HOVER)))
            .child(div().flex_shrink_0().w(px(8.)).h(px(8.)).rounded_full().bg(rgb(dot)))
            .child(div().flex_1().min_w_0().child(plain(line)))
    }))
}

/// One row per file or message, newest first.
fn feed_table(entries: Vec<feed::Entry>) -> Div {
    let table = div().flex().flex_col().rounded_lg().bg(rgb(CARD)).border_1().border_color(rgb(LINE));
    if entries.is_empty() {
        return table.child(kit::empty_state("No activity yet", "Preview shows where files would go. Review and move asks before each one."));
    }
    table.children(entries.into_iter().enumerate().map(|(i, e)| {
        let color = match e.state { "Moved" | "Finished" => GREEN, "Needs review" | "Waiting" | "Partly done" => YELLOW,
            "Failed" => RED, "Info" => MUTED, _ => CYAN };
        let full = format!("{}\n{}", e.name, e.detail);
        div().id(("feed", i)).flex().items_center().gap_3().px_3().py_2().border_b_1().border_color(rgb(LINE))
            .hover(|s| s.bg(rgb(HOVER))).tooltip(kit::tip(full))
            .child(div().w(px(110.)).child(kit::pill(e.state, color)))
            .child(div().flex_1().min_w_0().flex().flex_col()
                .child(kit::one_line(e.name).text_size(px(13.)))
                .children((!e.detail.is_empty()).then(|| kit::one_line(e.detail).text_size(px(12.)).text_color(rgb(MUTED)))))
    }))
}

fn wrap() -> Div { div().flex().flex_wrap().gap_3().items_center() }

/// Glyphs from the icon font that ships with Windows.
fn icon(page: Page) -> &'static str {
    match page {
        Page::Home => "\u{E80F}",
        Page::Activity => "\u{E9D9}",
        Page::Queue => "\u{E8FD}",
        Page::History => "\u{E81C}",
        Page::Libraries => "\u{E8F1}",
        Page::Settings => "\u{E713}",
        Page::Setup => "\u{E90F}",
    }
}

impl Dashboard {
    fn home(&self, cx: &mut Cx) -> Div {
        let review = {
            let log = self.log.lock().unwrap();
            log.iter()
                .filter_map(|l| match records::parse(l) { Some(records::Record::Review { path, .. }) => Some(path), _ => None })
                .collect::<std::collections::HashSet<_>>().len()
        };
        let lib = &self.library;
        let watching = self.mode == Mode::Watch;
        let episodes: usize = lib.series.iter().map(|s| s.episodes).sum();
        let moved = self.history.iter().filter(|l| l.contains("| moved |")).count();
        let hero = div().flex().flex_wrap().items_center().gap_4().p_6().rounded_xl().bg(rgb(CARD)).border_1()
            .border_color(rgb(if watching { 0x1f5c3d } else { LINE })).shadow_lg()
            .child(div().w(px(14.)).h(px(14.)).rounded_full().bg(rgb(if watching { GREEN } else { GREY })))
            .child(div().flex_1().min_w(px(240.)).flex().flex_col().gap_1()
                .child(div().text_2xl().font_weight(FontWeight::BOLD).child(if watching { "Watching for downloads" } else { "Monitoring is off" }))
                .child(div().text_sm().text_color(rgb(MUTED)).child("Recognised files are moved without asking. New series always wait for you.")))
            .child(button("h-watch", if watching { "Stop monitoring" } else { "Start monitoring" }, if watching { GREY } else { BLUE }, cx, |this| this.toggle_watch()));
        let mut page = div().flex().flex_col().gap_4().child(hero).children(lib.problem.clone()).children(self.update_banner(cx));
        if review > 0 {
            page = page.child(div().flex().flex_wrap().items_center().gap_4().p_4().rounded_lg().border_1().border_color(rgb(YELLOW))
                .child(div().flex_1().child(format!("{review} item(s) need you")))
                .child(button("h-review", "Review now", BLUE, cx, |this| { this.goto(Page::Activity); this.start(Mode::Review); })));
        }
        // History lines are "age | state | name -> destination".
        let recent = self.history.iter().take(8).enumerate().filter_map(|(i, line)| {
            let mut part = line.splitn(3, " | ");
            let (age, state, files) = (part.next()?, part.next()?, part.next()?);
            let (name, rest) = files.split_once(" -> ")?;
            let (to, from) = rest.split_once(" | ").unwrap_or((rest, ""));
            let parent = std::path::Path::new(to).parent()?;
            let folder = parent.file_name()?.to_string_lossy().into_owned();
            let lower = folder.to_lowercase();
            // A season folder means an episode; show the series with it.
            let season = lower.trim_start_matches("season").trim_start_matches('s').trim().parse::<u32>().is_ok();
            let about = if season { format!("Episode · {} · {folder}", parent.parent()?.file_name()?.to_string_lossy()) }
                else { format!("Movie · {folder}") };
            let (open, full) = (to.to_string(), format!("{name}\n{to}"));
            let color = match state { "moved" => GREEN, "undone" => MUTED, _ => YELLOW };
            Some(div().flex().items_center().gap_3().px_3().h(px(52.)).border_b_1().border_color(rgb(LINE)).hover(|s| s.bg(rgb(HOVER)))
                .child(div().id(("recent", i)).flex_1().min_w_0().flex().flex_col().tooltip(kit::tip(if from.is_empty() { full } else { format!("{full}\nFrom: {from}") }))
                    .child(kit::one_line(name.to_string()).text_size(px(13.)))
                    .child(kit::one_line(about).text_size(px(12.)).text_color(rgb(MUTED))))
                .child(div().w(px(90.)).child(kit::pill(state, color)))
                .child(div().w(px(70.)).text_size(px(12.)).text_color(rgb(MUTED)).child(age.to_string()))
                .child(kit::icon_button(("recent-open", i), "\u{E838}", "Show in Explorer")
                    .on_click(cx.listener(move |_, _, _, _| super::system::reveal(&open)))))
        }).collect::<Vec<_>>();
        let table = div().flex().flex_col().rounded_lg().bg(rgb(CARD)).border_1().border_color(rgb(LINE));
        let table = if recent.is_empty() {
            table.child(kit::empty_state("Nothing organized yet", "Start monitoring, or preview what is in Incoming."))
        } else {
            table.children(recent)
        };
        let stat = |label: &'static str, value: usize| div().flex_1().min_w(px(110.)).px_4().py_3().flex().flex_col()
            .child(div().text_size(px(20.)).font_weight(FontWeight::BOLD).child(value.to_string()))
            .child(div().text_size(px(12.)).text_color(rgb(MUTED)).child(label));
        let waiting = self.queue.len();
        page.child(div().flex().flex_wrap().rounded_lg().bg(rgb(CARD)).border_1().border_color(rgb(LINE))
                .child(stat("Movies", lib.movies))
                .child(stat("Series", lib.series.len()))
                .child(stat("Episodes", episodes))
                .child(stat("Files organized", moved))
                .child(stat("In the queue", waiting)))
            .child(wrap()
                .child(button("h-preview", "Preview", GREY, cx, |this| { this.goto(Page::Activity); this.start(Mode::Preview); }))
                .child(button("h-move", "Review and move", GREY, cx, |this| { this.goto(Page::Activity); this.start(Mode::Review); }))
                .child(button("h-queue", "Open queue", GREY, cx, |this| this.goto(Page::Queue))))
            .child(div().font_weight(FontWeight::BOLD).child("Recently organized"))
            .child(table)
    }

    /// One editable setting. The first four are folders and get a Browse button.
    fn field(&self, i: usize, cx: &mut Cx) -> Div {
        let value = self.fields.get(i).cloned().unwrap_or_default();
        let active = i == self.selected;
        // The API key is never drawn.
        let mask = i >= 6;
        let shown = if active { textbox::shown(&value, self.cursor, mask) } else if mask { "*".repeat(value.chars().count()) } else { value };
        let mut input = div().flex().gap_2().items_center().child(
            div().id(("field", i)).flex_1().min_w_0().h(px(32.)).px_3().flex().items_center().overflow_hidden().whitespace_nowrap()
                .rounded_md().bg(rgb(DEEP)).border_1().border_color(rgb(if active { CYAN } else { LINE })).child(shown)
                .on_click(cx.listener(move |this, _, _, cx| { this.selected = i; this.cursor = usize::MAX; cx.notify(); })),
        );
        if i < 4 {
            input = input.child(
                div().id(("browse", i)).h(px(32.)).px_3().flex().items_center().flex_shrink_0().rounded_md().bg(rgb(GREY)).border_1()
                    .border_color(rgb(LINE)).cursor_pointer().text_size(px(13.)).hover(|s| s.bg(rgb(HOVER))).child("Browse...")
                    .on_click(cx.listener(move |this, _, _, cx| this.browse(i, cx))),
            );
        }
        div().flex().flex_col().gap_1().child(div().text_size(px(12.)).text_color(rgb(MUTED)).child(LABELS[i])).child(input)
    }

    fn setup(&self, window: &mut Window, cx: &mut Cx) -> Div {
        window.focus(&self.focus);
        const STEPS: [&str; 5] = ["Welcome", "Folders", "Dependencies", "Integrations", "Review"];
        let step = self.setup_step.min(4);
        let mut bar = wrap();
        for (n, name) in STEPS.iter().enumerate() {
            let color = if n == step { CYAN } else if n < step { GREEN } else { LINE };
            bar = bar.child(div().flex_1().min_w(px(90.)).pt_2().border_t_2().border_color(rgb(color)).text_size(px(12.))
                .text_color(rgb(if n == step { 0xffffff } else { MUTED })).child(format!("{}. {name}", n + 1)));
        }
        let (zip, probe) = self.tools;
        let tool = |found: bool, name: &str, help: &str| kit::pill(
            &format!("{name}: {}", if found { "found" } else { help }), if found { GREEN } else { YELLOW });
        let mut body = div().flex().flex_col().gap_3().p_4().rounded_lg().bg(rgb(CARD)).border_1().border_color(rgb(LINE));
        match step {
            0 => body = body.child(div().text_xl().font_weight(FontWeight::BOLD).child("Welcome to MediaFlow"))
                .child("It files downloaded movies and episodes into your media library.")
                .child(div().text_color(rgb(MUTED)).child("Setup does not move or change any of your media.")),
            1 => {
                for i in 0..4 { body = body.child(self.field(i, cx)); }
                body = body.child(wrap().child(button("s-create", "Create incoming folder", GREY, cx, |this| this.create_incoming())));
            }
            2 => body = body.child(tool(zip, "7-Zip", "not found. Install from 7-zip.org to open archives"))
                .child(tool(probe, "FFprobe", "not found. Optional: winget install Gyan.FFmpeg"))
                .child(wrap().child(button("s-check", "Check again", GREY, cx, |this| this.tools = super::data::tools()))),
            3 => {
                body = body.child(div().text_color(rgb(MUTED)).child("Both are optional. Leave them empty to skip."));
                for i in 5..8 { body = body.child(self.field(i, cx)); }
                body = body.child(wrap().child(button("s-test", "Save and test Emby", GREY, cx, |this| this.save_emby(true)))
                    .child(self.emby_status.lock().unwrap().clone()));
            }
            _ => {
                for i in 0..4 {
                    let path = self.fields.get(i).cloned().unwrap_or_default();
                    let ok = std::path::Path::new(&path).is_dir();
                    body = body.child(div().flex().items_center().gap_3()
                        .child(div().flex_1().min_w_0().child(kit::one_line(format!("{}: {path}", LABELS[i]))))
                        .child(kit::pill(if ok { "Found" } else { "Missing" }, if ok { GREEN } else { RED })));
                }
                body = body.child(tool(zip, "7-Zip", "not found")).child(tool(probe, "FFprobe", "not found"));
            }
        }
        let mut nav = wrap();
        if step > 0 {
            nav = nav.child(button("s-back", "Back", GREY, cx, |this| { this.setup_step -= 1; this.selected = usize::MAX; }));
        }
        nav = if step < 4 {
            nav.child(button("s-next", "Next", BLUE, cx, |this| { this.setup_step += 1; this.selected = usize::MAX; this.message.clear(); }))
        } else {
            nav.child(button("s-finish", "Save and preview", BLUE, cx, |this| {
                // Keys typed in step 4 are saved first; a bad address stops here.
                this.save_emby(false);
                if this.message.ends_with("saved.") { this.finish_setup(); }
            }))
        };
        div().flex().flex_col().gap_4().child(bar).child(body).child(nav).child(self.message.clone())
    }

    fn activity(&self, window: &mut Window, cx: &mut Cx) -> Div {
        let (ask, question) = self.question();
        let mut page = div().flex().flex_col().gap_4().child(
            wrap()
                .child(button("preview", "Preview", GREY, cx, |this| this.start(Mode::Preview)))
                .child(button("review", "Review and move", BLUE, cx, |this| this.start(Mode::Review)))
                .child(div().text_color(rgb(MUTED)).child("Both pause monitoring."))
                // Ends the engine. Files already moved stay moved and can be undone.
                .children((self.mode != Mode::Off).then(|| button("stop-run", "Stop", RED, cx, |this| this.stop()))),
        );
        if matches!(self.mode, Mode::Review | Mode::Preview | Mode::Undo) {
            let (step, text) = self.stage();
            page = page.child(progress::panel(step, &text, ask != Ask::Nothing));
        }
        if self.mode != Mode::Review {
            // Every item waiting for a decision, each one clickable.
            let mut seen = std::collections::HashSet::new();
            let waiting: Vec<(String, String)> = self.log.lock().unwrap().iter()
                .filter_map(|l| match records::parse(l) { Some(records::Record::Review { path, why }) => Some((path.to_string(), why.to_string())), _ => None })
                .filter(|(path, _)| !path.contains(".mediaflow") && std::path::Path::new(path).exists() && seen.insert(path.clone()))
                .collect();
            for (i, (path, why)) in waiting.into_iter().enumerate() {
                let name = path.rsplit(['/', '\\']).next().unwrap_or(&path).to_string();
                page = page.child(div().id(("need", i)).flex().items_center().gap_3().p_3().rounded_lg().bg(rgb(CARD)).border_1()
                    .border_color(rgb(YELLOW)).cursor_pointer().hover(|s| s.bg(rgb(HOVER)))
                    .child(div().flex_1().min_w_0().flex().flex_col().child(name)
                        .child(div().text_sm().text_color(rgb(MUTED)).child(why)))
                    .child(div().px_4().py_2().rounded_md().bg(rgb(BLUE)).text_sm().child("Review"))
                    .on_click(cx.listener(move |this, _, _, cx| { this.review_one(path.clone()); cx.notify(); })));
            }
        }
        if let (true, Some(card)) = (ask == Ask::Category, self.card()) {
            // Typing edits the folder name on the card.
            window.focus(&self.focus);
            page = page.child(self.review_card(card, cx));
        } else if ask != Ask::Nothing {
            let row = match ask {
                Ask::Category => wrap()
                    .child(button("tr", "Turkish series", BLUE, cx, |this| this.answer("t")))
                    .child(button("other", "Other series", BLUE, cx, |this| this.answer("o")))
                    .child(button("skip", "Skip", GREY, cx, |this| this.answer(""))),
                Ask::YesNo => wrap()
                    .child(button("yes", "Yes", BLUE, cx, |this| this.answer("y")))
                    .child(button("no", "No", GREY, cx, |this| this.answer("n"))),
                _ => {
                    window.focus(&self.focus);
                    let shown = textbox::shown(&self.typed, self.cursor, ask == Ask::Password);
                    wrap()
                        .child(div().min_w(px(320.)).px_3().py_2().rounded_md().border_1().border_color(rgb(CYAN)).child(shown))
                        .child(button("ok", "OK (Enter)", BLUE, cx, |this| { let text = this.typed.clone(); this.answer(&text); }))
                }
            };
            page = page.child(div().flex().flex_col().gap_2().p_4().rounded_lg().bg(rgb(0x1d2a3a)).child(question).child(row));
        }
        // Overall progress through Incoming while a preview or review runs.
        let progress = self.log.lock().unwrap().iter().rev().find_map(|l| match records::parse(l) {
            Some(records::Record::Progress { done, total }) if total > 0 => Some((done, total)),
            _ => None,
        });
        if let (Some((done, total)), true) = (progress, self.mode != Mode::Off) {
            page = page.child(div().flex().flex_col().gap_1()
                .child(div().text_sm().text_color(rgb(MUTED)).child(format!("Item {done} of {total}")))
                .child(div().h(px(6.)).rounded_full().bg(rgb(DEEP))
                    .child(div().h(px(6.)).rounded_full().bg(rgb(BLUE)).w(relative(done as f32 / total as f32)))));
        }
        let lines = self.log.lock().unwrap().clone();
        page.child(feed_table(feed::entries(&lines)))
    }

    fn queue_page(&self, cx: &mut Cx) -> Div {
        const TABS: [(&str, &[&str]); 5] = [("All", &[]), ("Waiting", &["waiting", "retry"]), ("Needs review", &["review"]),
            ("Failed", &["failed"]), ("Paused", &["paused", "cancelled"])];
        let matches = |tab: usize, status: &str| TABS[tab].1.is_empty() || TABS[tab].1.contains(&status);
        let mut tabs = div().flex().flex_wrap().items_center().gap_1();
        for (t, (label, _)) in TABS.iter().enumerate() {
            let count = self.queue.iter().filter(|(status, _, _)| matches(t, status)).count();
            let on = self.queue_filter == t;
            tabs = tabs.child(div().id(("tab", t)).h(px(28.)).px_3().flex().items_center().rounded_md().cursor_pointer().text_size(px(13.))
                .bg(rgb(if on { ACTIVE } else { BG })).text_color(rgb(if on { 0xffffff } else { MUTED })).hover(|s| s.bg(rgb(HOVER)))
                .child(format!("{label}  {count}"))
                .on_click(cx.listener(move |this, _, _, cx| { this.queue_filter = t; cx.notify(); })));
        }
        tabs = tabs.child(div().flex_1()).child(kit::icon_button("q-refresh", "\u{E72C}", "Refresh")
            .on_click(cx.listener(|this, _, _, cx| { this.refresh(); cx.notify(); })));

        let head = div().flex().gap_3().px_3().h(px(32.)).items_center().text_size(px(12.)).text_color(rgb(MUTED)).border_b_1().border_color(rgb(LINE))
            .child(div().flex_1().child("File")).child(div().w(px(110.)).child("Status")).child(div().w(px(160.)).child("Actions"));
        let rows = self.queue.iter().enumerate().filter(|(_, (status, _, _))| matches(self.queue_filter, status)).map(|(i, (status, path, detail))| {
            let act = |id: &'static str, glyph: &'static str, label: &'static str, command: &'static str, cx: &mut Cx| {
                kit::icon_button((id, i), glyph, label)
                    .on_click(cx.listener(move |this, _, _, cx| { this.queue_action(command, i); cx.notify(); }))
            };
            let name = path.rsplit(['/', '\\']).next().unwrap_or(path).to_string();
            let color = match status.as_str() { "review" => YELLOW, "failed" => RED, "paused" | "cancelled" => MUTED, _ => CYAN };
            let word = match status.as_str() { "review" => "Needs review", "failed" => "Failed", "paused" => "Paused",
                "cancelled" => "Cancelled", "retry" => "Retrying", _ => "Waiting" };
            let (open, review) = (path.clone(), path.clone());
            let full = if status == "failed" { format!("{path}\n{detail}") } else { path.clone() };
            let resume = status == "paused" || status == "cancelled" || status == "failed";
            div().flex().items_center().gap_3().px_3().h(px(44.)).border_b_1().border_color(rgb(LINE)).text_size(px(13.))
                .hover(|s| s.bg(rgb(HOVER)))
                .child(div().id(("q-name", i)).flex_1().min_w_0().tooltip(kit::tip(full)).child(kit::one_line(name)))
                .child(div().w(px(110.)).child(kit::pill(word, color)))
                .child(div().w(px(160.)).flex().gap_1()
                    .child(kit::icon_button(("q-review", i), "\u{E890}", "Review this file")
                        .on_click(cx.listener(move |this, _, _, cx| { this.review_one(review.clone()); cx.notify(); })))
                    .child(kit::icon_button(("q-open", i), "\u{E838}", "Show in Explorer")
                        .on_click(cx.listener(move |_, _, _, _| super::system::reveal(&open))))
                    .child(if resume { act("q-retry", "\u{E768}", "Retry or resume", "--retry", cx) } else { act("q-pause", "\u{E769}", "Pause", "--pause", cx) })
                    .child({
                        let path = path.clone();
                        kit::icon_button(("q-cancel", i), "\u{E711}", "Cancel")
                            .on_click(cx.listener(move |this, _, _, cx| { this.confirm = Some(Confirm::Cancel(path.clone())); cx.notify(); }))
                    }))
        }).collect::<Vec<_>>();
        let table = div().flex().flex_col().rounded_lg().bg(rgb(CARD)).border_1().border_color(rgb(LINE));
        let table = if rows.is_empty() {
            table.child(kit::empty_state("Nothing here", "Files appear once monitoring has seen them in Incoming."))
        } else {
            table.child(head).children(rows)
        };
        div().flex().flex_col().gap_3().child(tabs).child(table)
    }

    fn review_card(&self, card: Card, cx: &mut Cx) -> Div {
        let block = |title: &'static str| div().flex().flex_col().gap_2().p_4().rounded_lg().bg(rgb(CARD))
            .child(div().text_xs().text_color(rgb(MUTED)).child(title));
        let season = card.season.map_or("Season not in the name".to_string(), |s| format!("Season {s}"));
        let mut suggestion = block("SUGGESTION");
        if let Some(percent) = card.confidence() {
            suggestion = suggestion.child(div().h(px(6.)).rounded_full().bg(rgb(DEEP))
                .child(div().h(px(6.)).rounded_full().bg(rgb(GREEN)).w(relative(percent.min(100.) / 100.))));
        }
        let suggestion = suggestion.child(if card.suggestion.is_empty() { "Looking it up...".to_string() } else { card.suggestion.clone() });
        let matches = if card.matches.is_empty() { vec!["No online matches".to_string()] } else { card.matches.clone() };
        let folder = if self.folder.is_empty() { card.title.clone() } else { self.folder.clone() };
        let destination = match self.choice {
            None => "Choose Turkish or Other to see the destination".to_string(),
            Some(choice) => format!("{}\\{folder}\\{}", card.roots.get(choice).cloned().unwrap_or_default(),
                card.season.map_or("(season is asked next)".to_string(), |s| format!("S{s:02}"))),
        };
        let match_rows = matches.into_iter().enumerate().map(|(i, m)| {
            div().id(("match", i)).px_2().py_1().rounded_md().cursor_pointer().hover(|s| s.bg(rgb(HOVER))).child(m)
                .on_click(cx.listener(move |this, _, _, cx| { this.pick_match(i); cx.notify(); }))
        }).collect::<Vec<_>>();
        let tint = |on: bool| if on { BLUE } else { GREY };
        // One button for each of your own categories.
        let extra = card.roots.iter().enumerate().skip(2).map(|(i, root)| {
            let label = root.rsplit(['/', '\\']).next().unwrap_or(root).to_string();
            div().id(("cat", i)).px_4().py_2().rounded_md().cursor_pointer().text_sm().bg(rgb(tint(self.choice == Some(i)))).child(label)
                .on_click(cx.listener(move |this, _, _, cx| { this.choice = Some(i); cx.notify(); }))
        }).collect::<Vec<_>>();
        div().flex().flex_col().gap_3()
            .child(div().text_xl().font_weight(FontWeight::BOLD).child("New series found"))
            .child(div().text_2xl().font_weight(FontWeight::BOLD).child(card.title.clone()))
            .children(card.poster.clone().map(|p| img(p).w(px(150.)).h(px(220.)).rounded_lg()))
            .child(div().text_color(rgb(MUTED)).child(format!("{season} · Episode {} · {}", card.episode, card.file)))
            .child(suggestion)
            .child(wrap()
                .child(button("c-tr", "Turkish series", tint(self.choice == Some(0)), cx, |this| this.choice = Some(0)))
                .child(button("c-other", "Other series", tint(self.choice == Some(1)), cx, |this| this.choice = Some(1)))
                .children(extra))
            .child(block("ONLINE MATCHES (click one to use it)").children(match_rows))
            .child(block("FOLDER NAME (type to change)")
                .child(div().px_3().py_2().rounded_md().bg(rgb(DEEP)).border_1().border_color(rgb(CYAN)).child(textbox::shown(&self.folder, self.cursor, false)))
                .child(div().text_sm().text_color(rgb(MUTED)).child(destination)))
            .child(wrap()
                .child(button("c-search", "Search online for this name", GREY, cx, |this| this.search_online()))
                .child(div().id("c-existing").px_4().py_2().rounded_md().bg(rgb(GREY)).cursor_pointer().text_sm().child("Use an existing folder...")
                    .on_click(cx.listener(|this, _, _, cx| this.use_existing(cx)))))
            .child(wrap().justify_end()
                .child(button("c-skip", "Skip for now", GREY, cx, |this| this.answer("")))
                .child(button("c-ok", "Confirm and move", if self.choice.is_some() { GREEN } else { GREY }, cx, |this| this.confirm_card())))
    }

    fn history_page(&self, cx: &mut Cx) -> Div {
        let undo = if self.confirm_undo {
            button("undo", "Click again to undo", 0xb62324, cx, |this| { this.start(Mode::Undo); this.goto(Page::Activity); })
        } else {
            button("undo", "Undo last run", GREY, cx, |this| this.confirm_undo = true)
        };
        // Typing filters the list. Lines are "age | state | name -> destination".
        let wanted = self.query.to_lowercase();
        let found = self.history.iter().filter(|l| l.to_lowercase().contains(&wanted) && l.contains([" | ", " | moved | ", " | undone | "][self.hist_filter.min(2)])).take(100).enumerate().filter_map(|(i, line)| {
            let mut part = line.splitn(3, " | ");
            let (age, state, files) = (part.next()?, part.next()?, part.next()?);
            let (name, rest) = files.split_once(" -> ")?;
            let (to, from) = rest.split_once(" | ").unwrap_or((rest, ""));
            let folder_of = |p: &str| std::path::Path::new(p).parent().map(|p| p.display().to_string()).unwrap_or_default();
            let folder = folder_of(to);
            let (open, copy, full) = (to.to_string(), to.to_string(), format!("From: {from}\nTo: {to}"));
            let route = format!("{}  \u{2192}  {folder}", folder_of(from));
            let color = match state { "moved" => GREEN, "undone" => MUTED, _ => YELLOW };
            Some(div().flex().items_center().gap_3().px_3().h(px(52.)).border_b_1().border_color(rgb(LINE)).hover(|s| s.bg(rgb(HOVER)))
                .child(div().id(("h-name", i)).flex_1().min_w_0().flex().flex_col().tooltip(kit::tip(full))
                    .child(kit::one_line(name.to_string()).text_size(px(13.)))
                    .child(kit::one_line(route).text_size(px(12.)).text_color(rgb(MUTED))))
                .child(div().w(px(130.)).child(kit::pill(state, color)))
                .child(div().w(px(80.)).text_size(px(12.)).text_color(rgb(MUTED)).child(age.to_string()))
                .child(kit::icon_button(("h-open", i), "\u{E838}", "Show destination")
                    .on_click(cx.listener(move |_, _, _, _| super::system::reveal(&open))))
                .child(kit::icon_button(("h-copy", i), "\u{E8C8}", "Copy destination path")
                    .on_click(cx.listener(move |_, _, _, cx| cx.write_to_clipboard(gpui::ClipboardItem::new_string(copy.clone()))))))
        }).collect::<Vec<_>>();
        let problems = self.problems.clone();
        let table = div().flex().flex_col().rounded_lg().bg(rgb(CARD)).border_1().border_color(rgb(LINE));
        let table = if found.is_empty() {
            table.child(kit::empty_state("No matching moves", "Moves appear here once MediaFlow has filed something."))
        } else {
            table.children(found)
        };
        let mut tabs = div().flex().gap_1();
        for (t, label) in ["All", "Moved", "Undone"].into_iter().enumerate() {
            let on = self.hist_filter == t;
            tabs = tabs.child(div().id(("hist", t)).h(px(30.)).px_3().flex().items_center().rounded_md().cursor_pointer().text_size(px(13.))
                .bg(rgb(if on { ACTIVE } else { BG })).text_color(rgb(if on { 0xffffff } else { MUTED })).child(label)
                .on_click(cx.listener(move |this, _, _, cx| { this.hist_filter = t; cx.notify(); })));
        }
        let warning = if self.confirm_undo { "The last run's files will go back to Incoming, and monitoring stops." } else { "" };
        div().flex().flex_col().gap_3()
            .child(div().flex().gap_3().items_center()
                .child(div().flex_1().h(px(32.)).px_3().flex().items_center().gap_2().rounded_md().bg(rgb(DEEP)).border_1().border_color(rgb(LINE))
                    .child(div().font_family("Segoe MDL2 Assets").text_color(rgb(MUTED)).child("\u{E721}"))
                    .child(if self.query.is_empty() { "Type to search".to_string() } else { textbox::shown(&self.query, self.cursor, false) }))
                .child(tabs)
                .child(undo))
            .child(div().text_size(px(12.)).text_color(rgb(YELLOW)).child(warning))
            .child(table)
            .children((!problems.is_empty()).then(|| div().font_weight(FontWeight::BOLD).child("Recent problems")))
            .children((!problems.is_empty()).then(|| rows(problems.clone(), "")))
    }

    /// Series of one kind as a table. A click shows or hides the episodes.
    fn series_list(&self, turkish: bool, cx: &mut Cx) -> Div {
        let wanted = self.query.to_lowercase();
        let mut shown: Vec<_> = self.library.series.iter().enumerate()
            .filter(|(_, s)| s.turkish == turkish && s.name.to_lowercase().contains(&wanted)).collect();
        if self.lib_sort { shown.sort_by(|a, b| b.1.episodes.cmp(&a.1.episodes)); }
        let columns = |a: Div, b: String, c: String| div().flex().items_center().gap_3().px_3()
            .child(a.flex_1().min_w_0()).child(div().w(px(80.)).child(b)).child(div().w(px(80.)).child(c));
        let mut list = div().flex().flex_col().rounded_lg().bg(rgb(CARD)).border_1().border_color(rgb(LINE))
            .child(columns(div().child(if turkish { "Turkish series" } else { "Other series" }), "Seasons".into(), "Episodes".into())
                .h(px(32.)).text_size(px(12.)).text_color(rgb(MUTED)).border_b_1().border_color(rgb(LINE)));
        if shown.is_empty() {
            return list.child(kit::empty_state("No series to show", "Change the search, or add series folders in Settings."));
        }
        for (i, s) in shown {
            let folder = s.path.clone();
            list = list.child(div().id(("series", i)).cursor_pointer().hover(|s| s.bg(rgb(HOVER))).border_b_1().border_color(rgb(LINE))
                .child(columns(kit::one_line(s.name.clone()), s.seasons.to_string(), s.episodes.to_string()).h(px(36.)).text_size(px(13.)))
                .on_click(cx.listener(move |this, _, _, cx| { this.toggle_series(folder.clone()); cx.notify(); })));
            if let Some((_, episodes)) = self.expanded.as_ref().filter(|(f, _)| *f == s.path) {
                list = list.child(rows(episodes.clone(), "No video files."));
            }
        }
        list
    }

    fn libraries(&self, cx: &mut Cx) -> Div {
        let lib = &self.library;
        let seasons: usize = lib.series.iter().map(|s| s.seasons).sum();
        let episodes: usize = lib.series.iter().map(|s| s.episodes).sum();
        let mut tabs = div().flex().gap_1();
        for (t, label) in ["All", "Turkish", "Other"].into_iter().enumerate() {
            let on = self.lib_filter == t;
            tabs = tabs.child(div().id(("lib", t)).h(px(30.)).px_3().flex().items_center().rounded_md().cursor_pointer().text_size(px(13.))
                .bg(rgb(if on { ACTIVE } else { BG })).text_color(rgb(if on { 0xffffff } else { MUTED })).child(label)
                .on_click(cx.listener(move |this, _, _, cx| { this.lib_filter = t; cx.notify(); })));
        }
        let search = if self.query.is_empty() { "Type to search series".to_string() } else { textbox::shown(&self.query, self.cursor, false) };
        let sort = if self.lib_sort { "Sort: most episodes" } else { "Sort: name" };
        div().flex().flex_col().gap_3()
            .children(lib.problem.clone())
            .child(div().text_size(px(13.)).text_color(rgb(MUTED))
                .child(format!("{} movies · {} series · {seasons} seasons · {episodes} episodes", lib.movies, lib.series.len())))
            .child(wrap()
                .child(div().flex_1().min_w(px(180.)).h(px(32.)).px_3().flex().items_center().rounded_md().bg(rgb(DEEP)).border_1()
                    .border_color(rgb(LINE)).child(search))
                .child(tabs)
                .child(button("sort", sort, GREY, cx, |this| this.lib_sort = !this.lib_sort))
                .child(button("rebuild", "Rebuild index", GREY, cx, |this| this.rebuild_index())))
            .children((self.lib_filter != 2).then(|| self.series_list(true, cx)))
            .children((self.lib_filter != 1).then(|| self.series_list(false, cx)))
            .child("Remembered names")
            .child(self.message.clone())
            .children(self.names.iter().enumerate().map(|(i, (name, folder))| {
                wrap()
                    .child(div().id(("forget", i)).px_3().py_1().rounded_md().bg(rgb(GREY)).cursor_pointer().child("Forget")
                        .on_click(cx.listener(move |this, _, _, cx| { this.confirm = this.names.get(i).map(|(n, _)| Confirm::Forget(n.clone())); cx.notify(); })))
                    .child(div().id(("change", i)).px_3().py_1().rounded_md().bg(rgb(GREY)).cursor_pointer().child("Change folder...")
                        .on_click(cx.listener(move |this, _, _, cx| this.change_folder(i, cx))))
                    .child(format!("{} -> {folder}", name.trim()))
            }).collect::<Vec<_>>())
    }

    /// Extra series categories and movie folders.
    fn categories_panel(&self, cx: &mut Cx) -> Div {
        let mut panel = div().flex().flex_col().gap_2().p_4().rounded_lg().bg(rgb(CARD))
            .child("Your categories and extra folders")
            .child(div().text_sm().text_color(rgb(MUTED)).child("Removing one here never deletes its files."));
        for (i, (series, path)) in self.categories.iter().enumerate() {
            panel = panel.child(wrap()
                .child(div().id(("uncat", i)).px_3().py_1().rounded_md().bg(rgb(GREY)).cursor_pointer().text_sm().child("Remove")
                    .on_click(cx.listener(move |this, _, _, cx| { this.confirm = this.categories.get(i).map(|(_, p)| Confirm::Category(p.clone())); cx.notify(); })))
                .child(format!("{}: {}", if *series { "Series" } else { "Movies" }, path.display())));
        }
        panel.child(wrap()
            .child(div().id("add-series").px_4().py_2().rounded_md().bg(rgb(BLUE)).cursor_pointer().text_sm().child("Add series category...")
                .on_click(cx.listener(|this, _, _, cx| this.add_category(true, cx))))
            .child(div().id("add-movies").px_4().py_2().rounded_md().bg(rgb(GREY)).cursor_pointer().text_sm().child("Add movie folder...")
                .on_click(cx.listener(|this, _, _, cx| this.add_category(false, cx)))))
    }

    /// Shown on Home only when a newer release exists.
    fn update_banner(&self, cx: &mut Cx) -> Option<Div> {
        let text = match &*self.update.lock().unwrap() {
            Update::Available { version, .. } => format!("MediaFlow {version} is available"),
            Update::Downloading => "Downloading the update...".to_string(),
            _ => return None,
        };
        Some(wrap().p_4().rounded_lg().border_1().border_color(rgb(BLUE))
            .child(div().flex_1().child(text))
            .child(button("u-install", "Update now", BLUE, cx, |this| update::download(this.update.clone()))))
    }

    fn update_row(&self, cx: &mut Cx) -> Div {
        let state = match &*self.update.lock().unwrap() {
            Update::Idle => String::new(),
            Update::Checking => "Checking...".into(),
            Update::Latest => "You have the latest version.".into(),
            Update::Available { version, .. } => format!("{version} is available on Home."),
            Update::Downloading => "Downloading...".into(),
            Update::Ready(_) => "Installing...".into(),
            Update::Failed(why) => why.clone(),
        };
        let version = update::VERSION.map_or("local build, updates are off".to_string(), |v| format!("version {v}"));
        wrap().child(button("u-check", "Check for updates", GREY, cx, |this| update::check(this.update.clone())))
            .child(div().text_sm().text_color(rgb(MUTED)).child(format!("MediaFlow {version}")))
            .child(state)
    }

    fn settings(&self, window: &mut Window, cx: &mut Cx) -> Div {
        window.focus(&self.focus);
        const TABS: [(&str, &str, &[usize]); 9] = [
            ("General", "Version and updates.", &[]),
            ("Folders & Libraries", "Where downloads arrive and where they are filed.", &[0, 1, 2, 3]),
            ("Media Recognition", "How long to wait, how to name files and when to preselect a category.", &[4]),
            ("Archive Handling", "ZIP, RAR and 7z files are opened with 7-Zip.", &[]),
            ("Emby Integration", "Optional. Asks Emby to scan after files move.", &[5, 6]),
            ("Metadata Services", "TVmaze needs no key. A TMDb key adds more matches.", &[7]),
            ("Notifications", "What Windows tells you while monitoring.", &[]),
            ("Startup & Background", "How MediaFlow starts and what closing the window does.", &[]),
            ("Advanced", "Diagnostics.", &[]),
        ];
        let tab = self.settings_tab.min(TABS.len() - 1);
        let mut nav = div().flex().flex_col().gap_1().w(px(180.)).flex_shrink_0();
        for (t, (label, _, fields)) in TABS.iter().enumerate() {
            // Only a field on the visible page can receive typing.
            let first = fields.first().copied().unwrap_or(usize::MAX);
            let on = t == tab;
            nav = nav.child(div().id(("set", t)).h(px(30.)).px_3().flex().items_center().rounded_md().cursor_pointer().text_size(px(13.))
                .bg(rgb(if on { ACTIVE } else { BG })).text_color(rgb(if on { 0xffffff } else { MUTED })).hover(|s| s.bg(rgb(HOVER)))
                .child(*label)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.settings_tab = t;
                    this.selected = first;
                    this.cursor = usize::MAX;
                    this.message.clear();
                    cx.notify();
                })));
        }
        let (title, about, fields) = TABS[tab];
        let mut panel = div().flex().flex_col().gap_3().p_4().rounded_lg().bg(rgb(CARD)).border_1().border_color(rgb(LINE))
            .child(div().flex().flex_col().gap_1()
                .child(div().font_weight(FontWeight::BOLD).child(title))
                .child(div().text_size(px(12.)).text_color(rgb(MUTED)).child(about)));
        for &i in fields { panel = panel.child(self.field(i, cx)); }
        panel = match tab {
            0 => panel.child(self.update_row(cx)),
            1 => panel.child(wrap().child(button("save", "Save folders", BLUE, cx, |this| this.save()))),
            2 => {
                let sure = match self.opts.sure { 50 => "Preselect at: 50%", 80 => "Preselect at: 80%", 95 => "Preselect at: 95%", _ => "Preselect: never" };
                panel.child(switch("t-rename", "Tidy file names", "Rename files as they are moved.", self.opts.rename, cx, |this| this.toggle_rename()))
                    .child(wrap().child(button("t-sure", sure, GREY, cx, |this| this.cycle_sure()))
                        .child(button("save", "Save waiting time", BLUE, cx, |this| this.save())))
            }
            3 => panel.child(kit::pill(if self.tools.0 { "7-Zip found" } else { "7-Zip not found: install it from 7-zip.org" }, if self.tools.0 { GREEN } else { YELLOW })),
            4 => panel.child(wrap()
                .child(button("emby-save", "Save", BLUE, cx, |this| this.save_emby(false)))
                .child(button("emby-test", "Test connection", GREY, cx, |this| this.save_emby(true)))
                .child(self.emby_status.lock().unwrap().clone())),
            5 => panel.child(wrap().child(button("emby-save", "Save key", BLUE, cx, |this| this.save_emby(false)))),
            6 => panel.child(switch("t-notify", "Notifications", "Tell me about moves and items that need me.", self.opts.notify, cx, |this| this.toggle_notify())),
            7 => panel
                .child(switch("t-tray", "System tray icon", "Closing the window keeps MediaFlow running.", self.opts.tray, cx, |this| this.toggle_tray()))
                .child(switch("t-start", "Start with Windows", "Opens in the tray and starts monitoring.", self.autostart, cx, |this| this.toggle_autostart())),
            _ => {
                let log = if self.opts.log_all { "Log: everything" } else { "Log: events only" };
                panel.child(wrap().child(button("t-log", log, GREY, cx, |this| this.toggle_log())))
            }
        };
        let mut content = div().flex_1().min_w_0().flex().flex_col().gap_3().child(panel);
        if tab == 1 { content = content.child(self.categories_panel(cx)); }
        div().flex().gap_4().items_start().child(nav).child(content.child(self.message.clone()))
    }
}

impl Render for Dashboard {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let asking = self.question().0 != Ask::Nothing;
        let mut side = div().flex().flex_col().gap_1().w(px(220.)).h_full().flex_shrink_0().bg(rgb(SIDE)).border_r_1().border_color(rgb(LINE))
            .child(div().h(px(52.)).flex().items_center().gap_2().px_4().font_weight(FontWeight::BOLD)
                .child(div().w(px(22.)).h(px(22.)).rounded_md().bg(rgb(BLUE)).flex().items_center().justify_center()
                    .font_family("Segoe MDL2 Assets").text_size(px(10.)).text_color(rgb(0xffffff)).child("\u{E768}"))
                .child("MediaFlow"));
        for (page, label, group) in [(Page::Home, "Home", "OVERVIEW"), (Page::Activity, "Activity", ""), (Page::Queue, "Queue", ""), (Page::History, "History", ""),
            (Page::Libraries, "Libraries", "MEDIA"), (Page::Settings, "Settings", "APPLICATION"), (Page::Setup, "Setup", "")] {
            if !group.is_empty() {
                side = side.child(div().px_4().pt_4().pb_1().text_xs().font_weight(FontWeight::BOLD).text_color(rgb(MUTED)).child(group));
            }
            let active = self.page == page;
            let mut item = div().id(label).mx_2().px_2().h(px(30.)).text_size(px(13.)).flex().items_center().gap_2().rounded_md().cursor_pointer()
                .text_color(rgb(if active { 0xffffff } else { MUTED }))
                .hover(|s| s.bg(rgb(HOVER)))
                .child(div().w(px(20.)).font_family("Segoe MDL2 Assets").text_color(rgb(MUTED)).child(icon(page)))
                .child(div().flex_1().child(label))
                .on_click(cx.listener(move |this, _, _, cx| { this.goto(page); cx.notify(); }));
            if page == Page::Activity && asking {
                item = item.child(div().px_2().rounded_full().bg(rgb(RED)).text_xs().text_color(rgb(0xffffff)).child("1"));
            }
            side = side.child(if active { item.bg(rgb(ACTIVE)) } else { item });
        }
        let watching = self.mode == Mode::Watch;
        let status = match self.mode {
            Mode::Off => "Monitoring off",
            Mode::Watch => "Monitoring on",
            Mode::Preview => "Previewing",
            Mode::Review => "Reviewing",
            Mode::Undo => "Undoing",
        };
        // Status panel pinned to the bottom of the sidebar.
        side = side.child(div().flex_1()).child(
            div().flex().items_center().gap_2().p_3().border_t_1().border_color(rgb(LINE))
                .child(div().w(px(10.)).h(px(10.)).rounded_full().bg(rgb(if watching { GREEN } else { GREY })))
                .child(div().flex_1().text_sm().child(status))
                .child(button("side-watch", if watching { "Stop" } else { "Start" }, if watching { GREY } else { BLUE }, cx, |this| this.toggle_watch())),
        );

        if matches!(self.page, Page::History | Page::Libraries) { window.focus(&self.focus); }
        let (title, body): (&'static str, AnyElement) = match self.page {
            Page::Home => ("Home", self.home(cx).into_any_element()),
            Page::Activity => ("Activity", self.activity(window, cx).into_any_element()),
            Page::Queue => ("Queue", self.queue_page(cx).into_any_element()),
            Page::History => ("History", self.history_page(cx).into_any_element()),
            Page::Libraries => ("Libraries", self.libraries(cx).into_any_element()),
            Page::Setup => ("Setup", self.setup(window, cx).into_any_element()),
            Page::Settings => ("Settings", self.settings(window, cx).into_any_element()),
        };

        let subtitle = match self.page {
            Page::Home => "Your library at a glance",
            Page::Activity => "Preview, review and follow what is happening",
            Page::Queue => "Files waiting in Incoming",
            Page::History => "Every move, with undo",
            Page::Libraries => "What MediaFlow knows about your folders",
            Page::Settings => "Folders, services and behaviour",
            Page::Setup => "First-run checks",
        };

        div()
            .track_focus(&self.focus).on_key_down(cx.listener(Self::key))
            .size_full().flex().relative().bg(rgb(BG)).text_color(rgb(0xe3e6ec)).text_size(px(14.)).font_family("Segoe UI")
            .children(self.dialog(cx).map(gpui::deferred))
            .child(side)
            .child(
                div().flex_1().min_w_0().min_h_0().h_full().flex().flex_col()
                    .child(div().h(px(52.)).flex_shrink_0().flex().items_center().gap_3().px_6().border_b_1().border_color(rgb(LINE))
                        .child(div().font_weight(FontWeight::BOLD).child(title))
                        .child(div().text_size(px(12.)).text_color(rgb(MUTED)).child(subtitle))
                        .child(div().flex_1())
                        .children(self.toast.as_ref().map(|(text, _)| div().px_3().py_1().rounded_md().bg(rgb(GREY)).border_1()
                            .border_color(rgb(LINE)).text_size(px(12.)).child(text.clone()))))
                    .child(div().id(title).flex_1().min_h_0().overflow_y_scroll().p_6()
                        // Each screen fades in when it is opened.
                        .child(div().w_full().max_w(px(920.)).mx_auto().child(body)
                            .with_animation(title, Animation::new(Duration::from_millis(160)), |el, t| el.opacity(t)))),
            )
    }
}
