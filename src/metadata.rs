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

/// Audio language tags read by FFprobe. Empty if it is not installed or the file has none.
pub fn audio_languages(file: &std::path::Path) -> Vec<String> {
    let out = Command::new("ffprobe").args(["-v", "quiet", "-print_format", "json", "-show_streams", "-select_streams", "a"])
        .arg(file).stdin(Stdio::null()).output();
    let json: Option<Value> = out.ok().and_then(|o| serde_json::from_slice(&o.stdout).ok());
    json.iter().flat_map(|v| v["streams"].as_array().into_iter().flatten())
        .map(|s| text(&s["tags"]["language"]).to_lowercase()).filter(|l| !l.is_empty()).collect()
}

/// (show id, image address) of the first result whose title matches exactly.
fn poster_source(v: &Value, title: &str) -> Option<(u64, String)> {
    let want = normalize(title);
    let show = v.as_array()?.iter().map(|r| &r["show"]).find(|s| normalize(&text(&s["name"])) == want)?;
    let url = text(&show["image"]["medium"]);
    if !url.starts_with("https://static.tvmaze.com/") { return None; }
    Some((show["id"].as_u64()?, url))
}

/// Saves the poster for the window and returns the record that points to it.
fn poster(v: &Value, title: &str) -> Option<String> {
    std::env::var_os("MEDIAFLOW_EVENTS")?;
    let (id, url) = poster_source(v, title)?;
    let file = std::env::temp_dir().join(format!("mediaflow-poster-{id}.jpg"));
    let saved = file.exists() || Command::new("curl").args(["-sS", "--fail", "--max-time", "10", "-o"]).arg(&file).arg(&url)
        .status().map_or(false, |s| s.success());
    saved.then(|| format!("@poster\t{}", file.display()))
}

/// Only hits whose title equals the file's title count towards a suggestion.
fn describe(title: &str, hits: &[Hit]) -> (Vec<String>, Option<bool>) {
    let mut lines: Vec<String> = hits.iter()
        .map(|h| format!("MATCH       {}: {} ({}), language {}", h.source, h.name, h.year, h.language))
        .collect();
    let want = normalize(title);
    let exact: Vec<bool> = hits.iter()
        .filter(|h| normalize(&h.name) == want || normalize(&h.original) == want)
        .map(|h| h.turkish).collect();
    // None when nothing matches the title exactly, or the matches disagree.
    let turkish = match (exact.contains(&true), exact.contains(&false)) {
        (true, false) => Some(true),
        (false, true) => Some(false),
        (true, true) => { lines.push("NOTE        online matches disagree, so check the year".into()); None }
        _ => None,
    };
    (lines, turkish)
}

/// Likely films for a name with no year. Needs a TMDb key, and is advice only.
pub fn movie_matches(title: &str) -> Vec<String> {
    let Ok(key) = std::env::var("TMDB_API_KEY") else { return Vec::new() };
    let found = get("https://api.themoviedb.org/3/search/movie", &[("query", title), ("api_key", &key)]);
    found.iter().flat_map(|v| v["results"].as_array().into_iter().flatten()).take(3)
        .map(|m| format!("MATCH       TMDb movie: {} ({})", text(&m["title"]), year(&m["release_date"])))
        .collect()
}

pub fn report(title: &str) -> (Vec<String>, Option<bool>) {
    let mut hits = Vec::new();
    let mut problems = Vec::new();
    match get("https://api.tvmaze.com/search/shows", &[("q", title)]) {
        Some(v) => {
            hits.extend(tvmaze(&v));
            problems.extend(poster(&v, title));
        }
        None => problems.push("NOTE        TVmaze could not be reached".to_string()),
    }
    if let Ok(key) = std::env::var("TMDB_API_KEY") {
        match get("https://api.themoviedb.org/3/search/tv", &[("query", title), ("api_key", &key)]) {
            Some(v) => hits.extend(tmdb(&v)),
            None => problems.push("NOTE        TMDb lookup failed: check the connection and key".to_string()),
        }
    }
    let (lines, turkish) = describe(title, &hits);
    problems.extend(lines);
    (problems, turkish)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_posters_only_from_tvmaze() {
        let v: Value = serde_json::from_str(r#"[{"show":{"id":7,"name":"Yeralti","image":{"medium":"https://static.tvmaze.com/a.jpg"}}}]"#).unwrap();
        assert_eq!(poster_source(&v, "Yeraltı").unwrap().0, 7);
        assert!(poster_source(&v, "Other").is_none());
        let bad: Value = serde_json::from_str(r#"[{"show":{"id":7,"name":"X","image":{"medium":"file:///c"}}}]"#).unwrap();
        assert!(poster_source(&bad, "X").is_none());
    }

    #[test]
    fn reads_both_services() {
        let a: Value = serde_json::from_str(r#"[{"show":{"name":"Yeralti","language":"Turkish","premiered":"2026-01-01","network":null}}]"#).unwrap();
        let b: Value = serde_json::from_str(r#"{"results":[{"name":"Underground","original_name":"Yeraltı","original_language":"tr","origin_country":["TR"],"first_air_date":""}]}"#).unwrap();
        let mut hits = tvmaze(&a);
        hits.extend(tmdb(&b));
        let (lines, turkish) = describe("Yeralti", &hits);
        assert_eq!(lines[0], "MATCH       TVmaze: Yeralti (2026), language Turkish");
        assert!(lines[1].contains("year unknown"));
        assert_eq!(turkish, Some(true));
    }
}
