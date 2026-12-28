//! State behind the Review card: what the engine reported and what to answer it.
use super::{Ask, Dashboard};

pub struct Card {
    pub file: String, pub title: String, pub season: Option<u32>, pub episode: u32,
    pub turkish_root: String, pub other_root: String, pub matches: Vec<String>, pub suggestion: String,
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
            file: f[1].into(), title: f[2].into(), season: f[3].parse().ok(), episode: f[4].parse().ok()?,
            turkish_root: f[5].into(), other_root: f[6].into(),
            matches: after.iter().filter_map(|l| l.strip_prefix("MATCH       ")).map(String::from).collect(),
            suggestion: after.iter().find_map(|l| l.strip_prefix("SUGGESTION  ").or_else(|| l.strip_prefix("NOTE        "))).unwrap_or("").into(),
        })
    }

    pub(super) fn confirm_card(&mut self) {
        let (Some(card), Some(turkish)) = (self.card(), self.choice) else { return };
        self.pending = Some(card.file);
        self.answer(if turkish { "t" } else { "o" });
    }

    /// Runs on every tick: fills in a new card, then answers the follow-up questions already decided on it.
    pub(super) fn review_tick(&mut self) {
        let (ask, question) = self.question();
        if ask == Ask::Category {
            if let Some(card) = self.card() {
                if self.card_file != card.file {
                    self.choice = if card.suggestion.starts_with("Turkish series") { Some(true) }
                        else if card.suggestion.starts_with("Other series") { Some(false) }
                        else { None };
                    self.folder = card.title;
                    self.cursor = usize::MAX;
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
