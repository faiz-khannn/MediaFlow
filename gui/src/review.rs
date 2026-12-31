//! State behind the Review card: what the engine reported and what to answer it.
use super::{Ask, Dashboard};

pub struct Card {
    pub file: String, pub title: String, pub season: Option<u32>, pub episode: u32,
    pub poster: Option<std::path::PathBuf>, pub roots: Vec<String>, pub matches: Vec<String>, pub suggestion: String,
}

impl Card {
    /// "Turkish series (95%): reasons" gives 95.
    pub fn confidence(&self) -> Option<f32> {
        self.suggestion.split('(').nth(1)?.split('%').next()?.parse().ok()
    }
}

impl Dashboard {
    /// The newest "@card" record and the lookup lines that followed it.
    pub(super) fn card(&self) -> Option<Card> {
        let log = self.log.lock().unwrap();
        let start = log.iter().rposition(|l| l.starts_with("@card\t"))?;
        let f: Vec<&str> = log[start].split('\t').collect();
        if f.len() != 7 { return None; }
        let after = &log[start..];
        Some(Card {
            file: f[1].into(), title: f[2].into(), poster: after.iter().find_map(|l| l.strip_prefix("@poster\t")).map(std::path::PathBuf::from), season: f[3].parse().ok(), episode: f[4].parse().ok()?,
            // Turkish, Other, then your own categories.
            roots: [f[5], f[6]].into_iter()
                .chain(after.iter().filter_map(|l| l.strip_prefix("@category\t")?.split_once('\t').map(|(_, path)| path)))
                .map(String::from).collect(),
            matches: {
                // A manual search replaces what the automatic lookup found.
                let found = self.searched.lock().unwrap();
                let source = if found.is_empty() { after.iter() } else { found.iter() };
                let list: Vec<String> = source.filter_map(|l| l.strip_prefix("MATCH       ")).map(String::from).collect();
                list
            },
            suggestion: after.iter().find_map(|l| l.strip_prefix("SUGGESTION  ").or_else(|| l.strip_prefix("NOTE        "))).unwrap_or("").into(),
        })
    }

    /// Takes the folder name and category from a clicked match such as "TVmaze: Name (2019), language Turkish".
    pub(super) fn pick_match(&mut self, index: usize) {
        let Some(line) = self.card().and_then(|c| c.matches.get(index).cloned()) else { return };
        let Some((name, _)) = line.split_once(": ").and_then(|(_, rest)| rest.rsplit_once(" (")) else { return };
        let clean: String = name.chars().filter(|c| !r#"<>:"/\|?*"#.contains(*c)).collect();
        self.folder = clean.trim_end_matches(['.', ' ']).to_string();
        self.cursor = usize::MAX;
        self.choice = Some(if line.ends_with("language Turkish") || line.ends_with("language tr") { 0 } else { 1 });
    }

    pub(super) fn search_online(&mut self) {
        let title = self.folder.clone();
        let found = self.searched.clone();
        *found.lock().unwrap() = vec!["MATCH       Searching...".to_string()];
        std::thread::spawn(move || {
            let lines = Dashboard::engine_output(&["--search", &title]).lines().map(String::from).collect();
            *found.lock().unwrap() = lines;
        });
    }

    /// Lets the user point the card at a series folder that already exists.
    pub(super) fn use_existing(&mut self, cx: &mut gpui::Context<Self>) {
        let Some(card) = self.card() else { return };
        cx.spawn(async move |this, cx| {
            let Some(folder) = rfd::AsyncFileDialog::new().pick_folder().await else { return };
            let path = folder.path().to_path_buf();
            let same = |root: &str| path.parent().map_or(false, |p| p.to_string_lossy().eq_ignore_ascii_case(root.trim_end_matches('\\')));
            let Some(index) = (0..card.roots.len()).find(|&i| same(&card.roots[i])) else { return };
            let _ = this.update(cx, |this, cx| {
                if let Some(name) = path.file_name() {
                    this.folder = name.to_string_lossy().into_owned();
                    this.cursor = usize::MAX;
                    this.choice = Some(index);
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn confirm_card(&mut self) {
        let (Some(card), Some(choice)) = (self.card(), self.choice) else { return };
        self.pending = Some(card.file);
        let reply = match choice { 0 => "t".to_string(), 1 => "o".to_string(), n => (n - 1).to_string() };
        self.answer(&reply);
    }

    /// Runs on every tick: fills in a new card, then answers the follow-up questions already decided on it.
    pub(super) fn review_tick(&mut self) {
        let (ask, question) = self.question();
        if ask == Ask::Category {
            if let Some(card) = self.card() {
                if self.card_file != card.file {
                    let sure = card.confidence().map_or(false, |p| p >= self.opts.sure as f32);
                    self.choice = if !sure { None }
                        else if card.suggestion.starts_with("Turkish series") { Some(0) }
                        else if card.suggestion.starts_with("Other series") { Some(1) }
                        else { None };
                    self.folder = card.title;
                    self.cursor = usize::MAX;
                    self.searched.lock().unwrap().clear();
                    self.card_file = card.file;
                    // A new item never inherits an earlier confirmation.
                    self.pending = None;
                }
            }
            return;
        }
        let Some(file) = self.pending.clone() else { return };
        if ask == Ask::Text && question.starts_with("Folder name (") {
            let folder = self.folder.clone();
            self.answer(&folder);
        } else if ask == Ask::YesNo {
            // Only the plain move of the confirmed file is approved. Anything else is asked on screen.
            let planned = {
                let log = self.log.lock().unwrap();
                let expected = format!("WOULD MOVE  {file} -> ");
                log.len().checked_sub(3).map_or(false, |i| log[i].starts_with(&expected))
            };
            self.pending = None;
            if planned && question == "Move this file?" { self.answer("y"); }
        }
    }
}
