//! Turns the engine's output into one readable entry per event.

#[derive(Debug, PartialEq)]
pub struct Entry { pub state: &'static str, pub name: String, pub detail: String }

fn folder(path: &str) -> String {
    path.rsplit_once(['/', '\\']).map_or(String::new(), |(f, _)| f.to_string())
}

/// Newest first. Records ("@..."), answers and questions are left out.
pub fn entries(lines: &[String]) -> Vec<Entry> {
    let mut found: Vec<Entry> = Vec::new();
    for line in lines {
        if line.starts_with('@') || line.starts_with("> ") || line.ends_with("[y/N]") { continue; }
        if line == "MOVED" {
            if let Some(e) = found.iter_mut().rev().find(|e| e.state == "Ready") { e.state = "Moved"; }
            continue;
        }
        let tags = [("WOULD MOVE  ", "Ready"), ("REVIEW      ", "Needs review"), ("FAILED      ", "Failed"),
            ("WAITING     ", "Waiting"), ("ARCHIVE     ", "Archive"), ("DONE        ", "Finished"), ("PARTLY DONE ", "Partly done")];
        let (state, rest) = tags.iter().find_map(|(tag, state)| Some((*state, line.strip_prefix(tag)?))).unwrap_or(("Info", line.as_str()));
        let (name, detail) = match state {
            "Ready" => rest.split_once(" -> ").map_or((rest, String::new()), |(n, to)| (n, folder(to))),
            "Info" => (rest, String::new()),
            _ => rest.split_once(": ").map_or((rest, String::new()), |(n, why)| (n, why.to_string())),
        };
        let entry = Entry { state, name: name.trim().to_string(), detail };
        if found.last() != Some(&entry) { found.push(entry); }
    }
    found.reverse();
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_output_into_entries() {
        let lines: Vec<String> = ["WOULD MOVE  a.mkv -> E:\\tv\\Show\\S01\\a.mkv", "Move this file? [y/N]", "@ask yesno", "> y", "MOVED",
            "REVIEW      b.mkv: new series 'B': choose", "REVIEW      b.mkv: new series 'B': choose"].map(String::from).to_vec();
        let got = entries(&lines);
        assert_eq!(got.len(), 2);
        assert_eq!((got[0].state, got[0].name.as_str()), ("Needs review", "b.mkv"));
        assert_eq!((got[1].state, got[1].detail.as_str()), ("Moved", "E:\\tv\\Show\\S01"));
    }
}
