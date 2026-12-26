//! Optional TVmaze and TMDb lookups through Windows' built-in curl. Advice only.
use mediaflow::normalize;
use serde_json::Value;
use std::{io::Write, process::{Command, Stdio}};

struct Hit { source: &'static str, name: String, original: String, year: String, language: String, turkish: bool }

/// The request goes through stdin, so an API key never appears in the process list.
fn get(url: &str, params: &[(&str, &str)]) -> Option<Value> {
    let mut child = Command::new("curl").args(["-sS", "-G", "--fail", "--max-time", "10", "-K", "-"])
        .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
    let mut config = format!("url = \"{url}\"\n");
    for (k, v) in params {
        let v: String = v.chars().map(|c| if c == '"' || c == '\\' || c.is_control() { ' ' } else { c }).collect();
        config.push_str(&format!("data-urlencode = \"{k}={v}\"\n"));
    }
    child.stdin.take()?.write_all(config.as_bytes()).ok()?;
    let out = child.wait_with_output().ok()?;
    if !out.status.success() { return None; }
    serde_json::from_slice(&out.stdout).ok()
}

fn text(v: &Value) -> String { v.as_str().unwrap_or("").to_string() }
fn year(v: &Value) -> String { v.as_str().and_then(|d| d.get(..4)).unwrap_or("year unknown").to_string() }

fn tvmaze(v: &Value) -> Vec<Hit> {
    v.as_array().into_iter().flatten().take(3).map(|r| {
        let s = &r["show"];
        let language = text(&s["language"]);
        let turkish = language == "Turkish" || s["network"]["country"]["code"] == "TR";
        Hit { source: "TVmaze", name: text(&s["name"]), original: String::new(), year: year(&s["premiered"]), language, turkish }
    }).collect()
}

fn tmdb(v: &Value) -> Vec<Hit> {
    v["results"].as_array().into_iter().flatten().take(3).map(|s| {
        let language = text(&s["original_language"]);
        let turkish = language == "tr" || s["origin_country"].as_array().map_or(false, |a| a.iter().any(|c| c == "TR"));
        Hit { source: "TMDb", name: text(&s["name"]), original: text(&s["original_name"]), year: year(&s["first_air_date"]), language, turkish }
    }).collect()
}

/// Only hits whose title equals the file's title count towards a suggestion.
fn describe(title: &str, hits: &[Hit]) -> Vec<String> {
    let mut lines: Vec<String> = hits.iter()
        .map(|h| format!("MATCH       {}: {} ({}), language {}", h.source, h.name, h.year, h.language))
        .collect();
    let want = normalize(title);
    let exact: Vec<bool> = hits.iter()
        .filter(|h| normalize(&h.name) == want || normalize(&h.original) == want)
        .map(|h| h.turkish).collect();
    lines.push(match (exact.contains(&true), exact.contains(&false)) {
        (true, false) => "SUGGESTION  Turkish series".into(),
        (false, true) => "SUGGESTION  Other series".into(),
        (true, true) => "NOTE        matches with this title disagree, so check the year".into(),
        _ => "NOTE        no online match with this exact title".into(),
    });
    lines
}

pub fn report(title: &str) -> Vec<String> {
    let mut hits = Vec::new();
    let mut problems = Vec::new();
    match get("https://api.tvmaze.com/search/shows", &[("q", title)]) {
        Some(v) => hits.extend(tvmaze(&v)),
        None => problems.push("NOTE        TVmaze could not be reached".to_string()),
    }
    if let Ok(key) = std::env::var("TMDB_API_KEY") {
        match get("https://api.themoviedb.org/3/search/tv", &[("query", title), ("api_key", &key)]) {
            Some(v) => hits.extend(tmdb(&v)),
            None => problems.push("NOTE        TMDb lookup failed: check the connection and key".to_string()),
        }
    }
    problems.extend(describe(title, &hits));
    problems
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_both_services() {
        let a: Value = serde_json::from_str(r#"[{"show":{"name":"Yeralti","language":"Turkish","premiered":"2026-01-01","network":null}}]"#).unwrap();
        let b: Value = serde_json::from_str(r#"{"results":[{"name":"Underground","original_name":"Yeraltı","original_language":"tr","origin_country":["TR"],"first_air_date":""}]}"#).unwrap();
        let mut hits = tvmaze(&a);
        hits.extend(tmdb(&b));
        let lines = describe("Yeralti", &hits);
        assert_eq!(lines[0], "MATCH       TVmaze: Yeralti (2026), language Turkish");
        assert!(lines[1].contains("year unknown"));
        assert_eq!(lines[2], "SUGGESTION  Turkish series");
    }
}
