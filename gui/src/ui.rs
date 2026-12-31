//! Sidebar and screens.
use super::{data::LABELS, records, textbox, update::{self, Update}, review::Card, Ask, Dashboard, Mode, Page};
use gpui::{div, img, prelude::*, px, relative, rgb, AnyElement, Context, Div, FontWeight, Stateful, Window};

const BG: u32 = 0x313338;
const SIDE: u32 = 0x2b2d31;
const DEEP: u32 = 0x1e1f22;
const CARD: u32 = 0x2b2d31;
const BLUE: u32 = 0x5865f2;
const GREY: u32 = 0x4e5058;
const CYAN: u32 = 0x949cf7;
const MUTED: u32 = 0x949ba4;
const HOVER: u32 = 0x35373c;
const ACTIVE: u32 = 0x404249;
const GREEN: u32 = 0x23a55a;
const YELLOW: u32 = 0xf0b232;
const RED: u32 = 0xda373c;

type Cx<'a> = Context<'a, Dashboard>;

fn button(id: &'static str, label: &'static str, color: u32, cx: &mut Cx, action: impl Fn(&mut Dashboard) + 'static) -> Stateful<Div> {
    div().id(id).px_4().py_2().rounded_md().bg(rgb(color)).cursor_pointer().text_sm().font_weight(FontWeight::MEDIUM)
        .hover(|s| s.opacity(0.85)).child(label)
        .on_click(cx.listener(move |this, _, _, cx| { action(this); cx.notify(); }))
}

fn card(title: &'static str, value: String) -> Div {
    div().flex().flex_col().p_4().gap_1().min_w(px(160.)).rounded_lg().bg(rgb(CARD)).border_1().border_color(rgb(DEEP))
        .child(div().text_sm().text_color(rgb(MUTED)).child(title))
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
    let list = div().p_2().rounded_lg().bg(rgb(CARD)).text_sm();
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
        let hero = div().flex().flex_wrap().items_center().gap_4().p_6().rounded_lg().bg(rgb(CARD))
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
        let recent = self.history.iter().take(5).filter_map(|line| {
            let mut part = line.splitn(3, " | ");
            let (age, state, files) = (part.next()?, part.next()?, part.next()?);
            let (name, to) = files.split_once(" -> ")?;
            let folder = std::path::Path::new(to).parent()?.file_name()?.to_string_lossy().into_owned();
            Some(div().flex().items_center().gap_3().p_3().rounded_lg().bg(rgb(CARD))
                .child(div().flex_1().min_w_0().flex().flex_col()
                    .child(name.to_string())
                    .child(div().text_sm().text_color(rgb(MUTED)).child(format!("{state} · {folder}"))))
                .child(div().text_sm().text_color(rgb(MUTED)).child(age.to_string())))
        }).collect::<Vec<_>>();
        let empty = recent.is_empty();
        page.child(wrap()
                .child(card("Movies", lib.movies.to_string()))
                .child(card("Series", lib.series.len().to_string()))
                .child(card("Episodes", episodes.to_string()))
                .child(card("Files organized", moved.to_string())))
            .child(div().font_weight(FontWeight::BOLD).child("Recently organized"))
            .children(recent)
            .children(empty.then(|| div().text_color(rgb(MUTED)).child("Nothing has been moved yet.")))
    }

    /// One editable setting. The first four are folders and get a Browse button.
    fn field(&self, i: usize, cx: &mut Cx) -> Div {
        let value = self.fields.get(i).cloned().unwrap_or_default();
        let active = i == self.selected;
        // The API key is never drawn.
        let mask = i >= 6;
        let shown = if active { textbox::shown(&value, self.cursor, mask) } else if mask { "*".repeat(value.chars().count()) } else { value };
        let mut row = div().flex().flex_col().gap_1().child(LABELS[i]).child(
            div().id(("field", i)).px_3().py_2().rounded_md().bg(rgb(DEEP)).border_1()
                .border_color(rgb(if active { CYAN } else { GREY })).child(shown)
                .on_click(cx.listener(move |this, _, _, cx| { this.selected = i; this.cursor = usize::MAX; cx.notify(); })),
        );
        if i < 4 {
            row = row.child(wrap().child(
                div().id(("browse", i)).px_3().py_1().rounded_md().bg(rgb(GREY)).cursor_pointer().text_sm().child("Browse...")
                    .on_click(cx.listener(move |this, _, _, cx| this.browse(i, cx))),
            ));
        }
        row
    }

    fn setup(&self, window: &mut Window, cx: &mut Cx) -> Div {
        window.focus(&self.focus);
        let (zip, probe) = self.tools;
        let tool = |found: bool, name: &str, use_for: &str| div().flex().gap_3().items_center()
            .child(div().w(px(10.)).h(px(10.)).rounded_full().bg(rgb(if found { GREEN } else { YELLOW })))
            .child(format!("{name}: {} ({use_for})", if found { "found" } else { "not found, optional" }));
        let mut page = div().flex().flex_col().gap_4()
            .child(div().text_2xl().font_weight(FontWeight::BOLD).child("Welcome to MediaFlow"))
            .child(div().text_color(rgb(MUTED)).child("Check your folders. Nothing moves during setup."));
        for i in 0..4 { page = page.child(self.field(i, cx)); }
        page.child(tool(zip, "7-Zip", "opens archives"))
            .child(tool(probe, "FFprobe", "reads audio language"))
            .child(wrap()
                .child(button("s-create", "Create incoming folder", GREY, cx, |this| this.create_incoming()))
                .child(button("s-check", "Check tools again", GREY, cx, |this| this.tools = super::data::tools()))
                .child(button("s-finish", "Save and preview", BLUE, cx, |this| this.finish_setup())))
            .child(self.message.clone())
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
        if self.mode == Mode::Review && ask == Ask::Nothing {
            page = page.child(div().text_color(rgb(MUTED)).child("Checking... a new series can take a few seconds to look up."));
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
        let lines = self.log.lock().unwrap().iter().rev().cloned().collect();
        page.child(rows(lines, "No activity yet."))
    }

    fn queue_page(&self, cx: &mut Cx) -> Div {
        div().flex().flex_col().gap_3()
            .child(wrap().child(button("q-refresh", "Refresh", GREY, cx, |this| this.refresh()))
                .child(div().text_color(rgb(MUTED)).child("Files waiting in Incoming. Pause and Cancel stop monitoring from moving a file.")))
            .children(self.queue.iter().enumerate().map(|(i, (status, path, detail))| {
                let shown_path = path.clone();
                let act = |id: &'static str, label: &'static str, command: &'static str, cx: &mut Cx| {
                    div().id((id, i)).px_3().py_1().rounded_md().bg(rgb(GREY)).cursor_pointer().text_sm().child(label)
                        .on_click(cx.listener(move |this, _, _, cx| { this.queue_action(command, i); cx.notify(); }))
                };
                let name = path.rsplit(['/', '\\']).next().unwrap_or(path).to_string();
                div().flex().flex_wrap().gap_3().items_center().p_3().rounded_lg().bg(rgb(CARD))
                    .child(div().flex_1().min_w(px(220.)).flex().flex_col().child(name)
                        .child(div().text_sm().text_color(rgb(MUTED)).child(if detail.is_empty() { path.clone() } else { format!("{detail} · {path}") })))
                    .child(div().id(("q-open", i)).px_3().py_1().rounded_md().bg(rgb(GREY)).cursor_pointer().text_sm().child("Open folder")
                        .on_click(cx.listener(move |_, _, _, _| super::system::reveal(&shown_path))))
                    .child(div().text_color(rgb(MUTED)).child(status.clone()))
                    .child(act("pause", "Pause", "--pause", cx))
                    .child(act("cancel", "Cancel", "--cancel", cx))
                    .child(act("retry", "Retry / resume", "--retry", cx))
            }).collect::<Vec<_>>())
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
        let found = self.history.iter().filter(|l| l.to_lowercase().contains(&wanted)).take(100).enumerate().map(|(i, line)| {
            let to = line.split_once(" -> ").map(|(_, to)| to.to_string()).unwrap_or_default();
            div().flex().items_center().gap_3().p_3().rounded_lg().bg(rgb(CARD)).text_sm()
                .child(div().flex_1().min_w_0().child(line.clone()))
                .child(div().id(("reveal", i)).px_3().py_1().rounded_md().bg(rgb(GREY)).cursor_pointer().child("Open folder")
                    .on_click(cx.listener(move |_, _, _, _| super::system::reveal(&to))))
        }).collect::<Vec<_>>();
        let problems = self.problems.clone();
        div().flex().flex_col().gap_3()
            .child(wrap().child(undo).child(div().text_color(rgb(MUTED)).child("Undo also stops monitoring.")))
            .child(div().px_3().py_2().rounded_md().bg(rgb(DEEP)).border_1().border_color(rgb(CYAN))
                .child(format!("Search: {}", textbox::shown(&self.query, self.cursor, false))))
            .children(found.is_empty().then(|| div().text_color(rgb(MUTED)).child("Nothing to show.")))
            .children(found)
            .children((!problems.is_empty()).then(|| div().font_weight(FontWeight::BOLD).child("Recent problems")))
            .children((!problems.is_empty()).then(|| rows(problems.clone(), "")))
    }

    /// Series of one kind. A click shows or hides the episodes.
    fn series_list(&self, turkish: bool, cx: &mut Cx) -> Div {
        let mut list = div().flex().flex_col().gap_1();
        for (i, s) in self.library.series.iter().enumerate().filter(|(_, s)| s.turkish == turkish) {
            let folder = s.path.clone();
            list = list.child(div().id(("series", i)).p_3().rounded_lg().bg(rgb(CARD)).cursor_pointer().hover(|s| s.bg(rgb(HOVER)))
                .child(format!("{}  ·  {} season folder(s), {} episode(s)", s.name, s.seasons, s.episodes))
                .on_click(cx.listener(move |this, _, _, cx| { this.toggle_series(folder.clone()); cx.notify(); })));
            if let Some((_, episodes)) = self.expanded.as_ref().filter(|(f, _)| *f == s.path) {
                list = list.child(rows(episodes.clone(), "No video files."));
            }
        }
        list
    }

    fn libraries(&self, cx: &mut Cx) -> Div {
        let lib = &self.library;
        div().flex().flex_col().gap_4()
            .children(lib.problem.clone())
            .child(wrap().child(card("Movies", lib.movies.to_string()))
                .child(button("rebuild", "Rebuild index", GREY, cx, |this| this.rebuild_index())))
            .child("Turkish series")
            .child(self.series_list(true, cx))
            .child("Other series")
            .child(self.series_list(false, cx))
            .child("Remembered names")
            .child(self.message.clone())
            .children(self.names.iter().enumerate().map(|(i, (name, folder))| {
                wrap()
                    .child(div().id(("forget", i)).px_3().py_1().rounded_md().bg(rgb(GREY)).cursor_pointer().child("Forget")
                        .on_click(cx.listener(move |this, _, _, cx| { this.forget(i); cx.notify(); })))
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
                    .on_click(cx.listener(move |this, _, _, cx| { this.remove_category(i); cx.notify(); })))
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
        let mut form = div().flex().flex_col().gap_2();
        for i in 0..self.fields.len() { form = form.child(self.field(i, cx)); }
        form = form.child(self.categories_panel(cx));
        form = form.child(self.update_row(cx));
        let tray = if self.opts.tray { "System tray icon: ON" } else { "System tray icon: OFF" };
        let notify = if self.opts.notify { "Notifications: ON" } else { "Notifications: OFF" };
        let start = if self.autostart { "Start with Windows: ON" } else { "Start with Windows: OFF" };
        let log = if self.opts.log_all { "Log: everything" } else { "Log: events only" };
        let sure = match self.opts.sure { 50 => "Preselect at: 50%", 80 => "Preselect at: 80%", 95 => "Preselect at: 95%", _ => "Preselect: never" };
        let emby = self.emby_status.lock().unwrap().clone();
        form.child(wrap()
            .child(button("save", "Save folders", BLUE, cx, |this| this.save()))
            .child(button("emby-save", "Save keys and Emby", GREY, cx, |this| this.save_emby(false)))
            .child(button("emby-test", "Test Emby connection", GREY, cx, |this| this.save_emby(true)))
            .child(self.message.clone())
            .child(emby))
            .child(wrap().mt_4()
                .child(button("t-tray", tray, GREY, cx, |this| this.toggle_tray()))
                .child(button("t-notify", notify, GREY, cx, |this| this.toggle_notify()))
                .child(button("t-start", start, GREY, cx, |this| this.toggle_autostart()))
                .child(button("t-log", log, GREY, cx, |this| this.toggle_log()))
                .child(button("t-sure", sure, GREY, cx, |this| this.cycle_sure()))
                .child(button("t-rename", if self.opts.rename { "Tidy file names: ON" } else { "Tidy file names: OFF" }, GREY, cx, |this| this.toggle_rename())))
            .child(div().text_sm().text_color(rgb(MUTED)).child("Switches apply at once. Start with Windows opens in the tray and starts monitoring."))
    }
}

impl Render for Dashboard {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let asking = self.question().0 != Ask::Nothing;
        let mut side = div().flex().flex_col().gap_1().w(px(232.)).h_full().flex_shrink_0().bg(rgb(SIDE))
            .child(div().h(px(48.)).flex().items_center().px_4().border_b_1().border_color(rgb(DEEP))
                .font_weight(FontWeight::BOLD).child("MediaFlow"));
        for (page, label, group) in [(Page::Home, "Home", "OVERVIEW"), (Page::Activity, "Activity", ""), (Page::Queue, "Queue", ""), (Page::History, "History", ""),
            (Page::Libraries, "Libraries", "MEDIA"), (Page::Settings, "Settings", "APP"), (Page::Setup, "Setup", "")] {
            if !group.is_empty() {
                side = side.child(div().px_4().pt_4().pb_1().text_xs().font_weight(FontWeight::BOLD).text_color(rgb(MUTED)).child(group));
            }
            let active = self.page == page;
            let mut item = div().id(label).mx_2().px_2().py_1().flex().items_center().gap_2().rounded_md().cursor_pointer()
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
            div().flex().items_center().gap_2().p_3().bg(rgb(0x232428))
                .child(div().w(px(10.)).h(px(10.)).rounded_full().bg(rgb(if watching { GREEN } else { GREY })))
                .child(div().flex_1().text_sm().child(status))
                .child(button("side-watch", if watching { "Stop" } else { "Start" }, if watching { GREY } else { BLUE }, cx, |this| this.toggle_watch())),
        );

        if self.page == Page::History { window.focus(&self.focus); }
        let (title, body): (&'static str, AnyElement) = match self.page {
            Page::Home => ("Home", self.home(cx).into_any_element()),
            Page::Activity => ("Activity", self.activity(window, cx).into_any_element()),
            Page::Queue => ("Queue", self.queue_page(cx).into_any_element()),
            Page::History => ("History", self.history_page(cx).into_any_element()),
            Page::Libraries => ("Libraries", self.libraries(cx).into_any_element()),
            Page::Setup => ("Setup", self.setup(window, cx).into_any_element()),
            Page::Settings => ("Settings", self.settings(window, cx).into_any_element()),
        };

        div()
            .track_focus(&self.focus).on_key_down(cx.listener(Self::key))
            .size_full().flex().bg(rgb(BG)).text_color(rgb(0xdbdee1)).font_family("Segoe UI")
            .child(side)
            .child(
                div().flex_1().min_w_0().min_h_0().h_full().flex().flex_col()
                    .child(div().h(px(48.)).flex_shrink_0().flex().items_center().px_6().border_b_1().border_color(rgb(DEEP))
                        .font_weight(FontWeight::BOLD).child(title))
                    .child(div().id(title).flex_1().min_h_0().overflow_y_scroll().p_6().child(body)),
            )
    }
}
