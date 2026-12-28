//! The engine's "@event" records. The window acts on these, never on message wording.
use std::path::Path;

#[derive(Debug, PartialEq)]
pub enum Record<'a> {
    Moved { from: &'a str, to: &'a str },
    Review { path: &'a str, why: &'a str },
    Failed { path: &'a str, why: &'a str },
    Progress { done: usize, total: usize },
}

pub fn parse(line: &str) -> Option<Record<'_>> {
    let mut part = line.strip_prefix("@event\t")?.splitn(3, '\t');
    let (kind, a, b) = (part.next()?, part.next()?, part.next()?);
    match kind {
        "moved" => Some(Record::Moved { from: a, to: b }),
        "review" => Some(Record::Review { path: a, why: b }),
        "failed" => Some(Record::Failed { path: a, why: b }),
        "progress" => {
            let (done, total) = b.split_once('/')?;
            Some(Record::Progress { done: done.parse().ok()?, total: total.parse().ok()? })
        }
        _ => None,
    }
}

fn name(path: &str) -> String {
    Path::new(path).file_name().map_or_else(|| path.to_string(), |n| n.to_string_lossy().into_owned())
}

impl Record<'_> {
    pub fn notice(&self) -> String {
        match self {
            Record::Moved { from, .. } => format!("Moved {}", name(from)),
            Record::Review { path, why } => format!("{} needs you: {why}", name(path)),
            Record::Failed { path, why } => format!("Problem with {}: {why}", name(path)),
            Record::Progress { done, total } => format!("Item {done} of {total}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_records_and_ignores_other_lines() {
        assert_eq!(parse("@event\tmoved\ta.mkv\tb.mkv"), Some(Record::Moved { from: "a.mkv", to: "b.mkv" }));
        assert_eq!(parse("@event\treview\ta.mkv\tnew series").unwrap().notice(), "a.mkv needs you: new series");
        assert_eq!(parse("MOVED"), None);
        assert_eq!(parse("@event\tunknown\ta\tb"), None);
    }
}
