//! Parsing, library matching and planning. Nothing here writes to disk.
use std::{fs, io, path::{Path, PathBuf}};

const VIDEO: &[&str] = &["mkv","mp4","avi","mov","wmv","m4v","ts","mpg","mpeg","webm"];
const SUBS: &[&str] = &["srt","ass","ssa","sub","idx","vtt"];
const TEMP: &[&str] = &["part","crdownload","tmp","download"];
const ARCHIVE: &[&str] = &["zip","rar","7z"];

#[derive(Debug, PartialEq)]
pub enum Kind {
    Movie { year: u16 },
    Episode { season: Option<u32>, episode: u32 },
    Unknown,
}

#[derive(Debug)]
pub struct Media { pub title: String, pub year: Option<u16>, pub kind: Kind }

#[derive(Debug, PartialEq)]
pub enum Plan { Move(PathBuf), Duplicate(String, PathBuf), Review(String), Ignore }

pub struct Libraries { pub movies: PathBuf, pub turkish: PathBuf, pub other: PathBuf, pub more_series: Vec<PathBuf>, pub more_movies: Vec<PathBuf> }

impl Libraries {
    pub fn series_roots(&self) -> Vec<&Path> {
        [&self.turkish, &self.other].into_iter().chain(&self.more_series).map(PathBuf::as_path).collect()
    }
    /// New movies go to the first one.
    pub fn movie_roots(&self) -> Vec<&Path> {
        std::iter::once(&self.movies).chain(&self.more_movies).map(PathBuf::as_path).collect()
    }
}

fn ext(p: &Path) -> String {
    p.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase()
}
fn num(s: &str, max_len: usize) -> Option<u32> {
    if s.is_empty() || s.len() > max_len || !s.bytes().all(|b| b.is_ascii_digit()) { return None; }
    s.parse().ok()
}
fn year(s: &str) -> Option<u16> {
    if s.len() != 4 { return None; }
    num(s, 4).filter(|y| (1900..=2099).contains(y)).map(|y| y as u16)
}
fn tokens(s: &str) -> Vec<&str> {
    s.split(|c: char| " ._-()[]".contains(c)).filter(|t| !t.is_empty()).collect()
}
/// Lowercases and ignores separators and Turkish accents, so "Yeraltı" equals "Yeralti".
pub fn normalize(s: &str) -> String {
    let plain: String = s.chars().map(|c| match c {
        'ı' | 'İ' | 'î' => 'i', 'ş' | 'Ş' => 's', 'ç' | 'Ç' => 'c', 'ğ' | 'Ğ' => 'g',
        'ö' | 'Ö' => 'o', 'ü' | 'Ü' => 'u', 'â' => 'a', _ => c,
    }).collect();
    tokens(&plain).join(" ").to_lowercase()
}

fn distance(a: &[char], b: &[char]) -> usize {
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.iter().enumerate() {
        let mut diagonal = row[0];
        row[0] = i + 1;
        for (j, y) in b.iter().enumerate() {
            let above = row[j + 1];
            row[j + 1] = (diagonal + usize::from(x != y)).min(above + 1).min(row[j] + 1);
            diagonal = above;
        }
    }
    row[b.len()]
}

/// Existing series that look like `title`. Suggestions only: nothing is matched from this.
fn similar(title: &str, libs: &Libraries) -> io::Result<Vec<String>> {
    let want: Vec<char> = normalize(title).chars().collect();
    let mut found = Vec::new();
    for root in libs.series_roots() {
        for p in entries(root)?.into_iter().filter(|p| p.is_dir()) {
            let key = folder_key(&name_of(&p)).0;
            let chars: Vec<char> = key.chars().collect();
            let score = 100 - distance(&want, &chars) * 100 / want.len().max(chars.len()).max(1);
            let initials: String = key.split(' ').filter_map(|w| w.chars().next()).collect();
            if score >= 75 || (want.len() > 1 && initials.chars().eq(want.iter().copied())) {
                found.push((score, name_of(&p)));
            }
        }
    }
    found.sort_by(|a, b| b.0.cmp(&a.0));
    Ok(found.into_iter().take(3).map(|f| f.1).collect())
}

/// Returns (season, episode, is_multi_episode) for a marker starting at t[i].
fn marker(t: &[String], i: usize) -> Option<(Option<u32>, u32, bool)> {
    let w = t[i].as_str();
    let next = |k: usize| t.get(i + k).map(String::as_str).unwrap_or("");
    if let Some((s, e)) = w.strip_prefix('s').and_then(|r| r.split_once('e')) {
        if let Some(s) = num(s, 2) {
            let mut parts = e.split('e');
            let first = num(parts.next()?, 3)?;
            // "S01E01-E02" tokenizes as two tokens
            let multi = parts.next().is_some() || next(1).strip_prefix('e').and_then(|n| num(n, 3)).is_some();
            return Some((Some(s), first, multi));
        }
    }
    if let Some((s, e)) = w.split_once('x') {
        if let (Some(s), Some(e)) = (num(s, 2), num(e, 3)) {
            if e < 200 { return Some((Some(s), e, false)); }
        }
    }
    if w == "season" && next(2) == "episode" {
        return Some((Some(num(next(1), 2)?), num(next(3), 3)?, false));
    }
    // Turkish naming: "1. Sezon 5. Bölüm", "Sezon 1 Bölüm 5", "28. Bölüm", "Bölüm 28".
    if w == "sezon" && next(2) == "bolum" {
        return Some((Some(num(next(1), 2)?), num(next(3), 3)?, false));
    }
    if let Some(n) = num(w, 3) {
        if next(1) == "sezon" && next(3) == "bolum" { return Some((Some(n), num(next(2), 3)?, false)); }
        if next(1) == "bolum" { return Some((None, n, false)); }
    }
    if w == "bolum" { return Some((None, num(next(1), 3)?, false)); }
    if w == "episode" { return Some((None, num(next(1), 3)?, false)); }
    if let Some(e) = w.strip_prefix('e').and_then(|n| if n.len() >= 2 { num(n, 3) } else { None }) {
        return Some((None, e, false));
    }
    None
}

pub fn parse(file_name: &str) -> Media {
    let stem = Path::new(file_name).file_stem().and_then(|s| s.to_str()).unwrap_or(file_name);
    let raw = tokens(stem);
    let low: Vec<String> = raw.iter().map(|t| normalize(t)).collect();
    for i in 0..low.len() {
        if let Some((season, episode, multi)) = marker(&low, i) {
            let mut end = i;
            let mut y = None;
            if end > 1 { if let Some(v) = year(&low[end - 1]) { y = Some(v); end -= 1; } }
            let kind = if multi { Kind::Unknown } else { Kind::Episode { season, episode } };
            return Media { title: raw[..end].join(" "), year: y, kind };
        }
    }
    // Last year-like token that is not the first word: "Blade Runner 2049 2017"
    match (1..low.len()).rev().find_map(|i| year(&low[i]).map(|y| (i, y))) {
        Some((i, y)) => Media { title: raw[..i].join(" "), year: Some(y), kind: Kind::Movie { year: y } },
        None => Media { title: raw.join(" "), year: None, kind: Kind::Unknown },
    }
}

/// Splits a folder name such as "Dark (2017)" into ("dark", Some(2017)).
fn folder_key(name: &str) -> (String, Option<u16>) {
    let mut t = tokens(name);
    let y = if t.len() > 1 { t.last().and_then(|l| year(l)) } else { None };
    if y.is_some() { t.pop(); }
    (normalize(&t.join(" ")), y)
}
fn name_of(p: &Path) -> String {
    p.file_name().unwrap_or_default().to_string_lossy().into_owned()
}
fn entries(dir: &Path) -> io::Result<Vec<PathBuf>> {
    fs::read_dir(dir)?.map(|e| e.map(|e| e.path())).collect()
}
fn matches(root: &Path, title: &str, y: Option<u16>) -> io::Result<Vec<PathBuf>> {
    let want = normalize(title);
    Ok(entries(root)?.into_iter().filter(|p| {
        let (k, fy) = folder_key(&name_of(p));
        p.is_dir() && k == want && (y.is_none() || fy.is_none() || y == fy)
    }).collect())
}
fn review(s: impl Into<String>) -> io::Result<Plan> { Ok(Plan::Review(s.into())) }

/// Errors if a library cannot be read, so a missing drive never looks like an empty library.
pub fn plan(file: &Path, libs: &Libraries) -> io::Result<Plan> { plan_with(file, libs, None) }

/// `known` is the series folder the user confirmed earlier for this title.
pub fn plan_with(file: &Path, libs: &Libraries, known: Option<&Path>) -> io::Result<Plan> {
    let e = ext(file);
    let e = e.as_str();
    if TEMP.contains(&e) { return Ok(Plan::Ignore); }
    if ARCHIVE.contains(&e) { return review("archive: extraction is not built yet"); }
    let is_video = VIDEO.contains(&e);
    if !is_video && !SUBS.contains(&e) { return review("unsupported file type"); }
    let name = name_of(file);
    let m = parse(&name);
    if m.title.is_empty() { return review("no title in filename"); }
    match m.kind {
        Kind::Unknown => review("cannot identify (no year or episode number, or multi-episode)"),
        Kind::Episode { season, episode } => {
            let mut found = Vec::new();
            for root in libs.series_roots() { found.extend(matches(root, &m.title, m.year)?); }
            if let Some(k) = known { found = vec![k.to_path_buf()]; }
            if found.is_empty() {
                let close = similar(&m.title, libs)?;
                let hint = if close.is_empty() { String::new() } else { format!(". Similar folders: {}", close.join(" | ")) };
                return review(format!("new series '{}': choose Turkish or other{hint}", m.title));
            }
            if found.len() > 1 { return review(format!("several series match: {found:?}")); }
            let mut season_dirs = Vec::new();
            for p in entries(&found[0])? {
                let n = name_of(&p).to_lowercase();
                let n = n.strip_prefix("season").or_else(|| n.strip_prefix('s'));
                if let Some(s) = n.and_then(|n| num(n.trim(), 2)) { if p.is_dir() { season_dirs.push((s, p)); } }
            }
            // No season in the name: accept the series' only season folder, never a guess.
            let season = match (season, season_dirs.as_slice()) {
                (Some(s), _) => s,
                (None, [(s, _)]) => *s,
                _ => return review("season number missing, and the series does not have exactly one season folder"),
            };
            let mut dirs: Vec<PathBuf> = season_dirs.into_iter().filter(|(s, _)| *s == season).map(|(_, p)| p).collect();
            if dirs.len() > 1 { return review("two folders for the same season"); }
            let dir = dirs.pop().unwrap_or_else(|| found[0].join(format!("S{season:02}")));
            let dest = dir.join(&name);
            if dest.exists() { return Ok(Plan::Duplicate("duplicate: destination exists".into(), dest)); }
            if is_video && dir.is_dir() {
                // Loose files in the series root are checked too.
                for p in entries(&dir)?.into_iter().chain(entries(&found[0])?) {
                    if VIDEO.contains(&ext(&p).as_str())
                        && matches!(parse(&name_of(&p)).kind, Kind::Episode { season: s, episode: n } if n == episode && s.map_or(true, |s| s == season)) {
                        return Ok(Plan::Duplicate(format!("duplicate episode: {}", p.display()), dest));
                    }
                }
            }
            Ok(Plan::Move(dest))
        }
        Kind::Movie { year } => {
            let mut existing = Vec::new();
            for root in libs.movie_roots() { existing.extend(entries(root)?); }
            for p in existing {
                let other = parse(&name_of(&p));
                if is_video && p.is_file() && VIDEO.contains(&ext(&p).as_str())
                    && other.year == Some(year) && normalize(&other.title) == normalize(&m.title) {
                    let dest = libs.movies.join(format!("{} ({year})", m.title)).join(&name);
                    return Ok(Plan::Duplicate(format!("duplicate movie: {}", p.display()), dest));
                }
            }
            let mut found = Vec::new();
            for root in libs.movie_roots() { found.extend(matches(root, &m.title, Some(year))?); }
            if found.len() > 1 { return review(format!("several movie folders match: {found:?}")); }
            let dir = found.pop().unwrap_or_else(|| libs.movies.join(format!("{} ({year})", m.title)));
            if is_video && dir.is_dir() && entries(&dir)?.iter().any(|p| VIDEO.contains(&ext(p).as_str())) {
                return Ok(Plan::Duplicate("duplicate or alternate release: folder already has a video".into(), dir.join(&name)));
            }
            let dest = dir.join(&name);
            if dest.exists() { return Ok(Plan::Duplicate("duplicate: destination exists".into(), dest)); }
            Ok(Plan::Move(dest))
        }
    }
}

/// The tidy name for a planned destination: "Show - S01E05.mkv" or "Title (Year).mkv".
/// A subtitle keeps its language ending, such as ".en".
pub fn tidy(dest: &Path) -> PathBuf {
    let name = name_of(dest);
    let e = ext(dest);
    let media = parse(&name);
    let Some(folder) = dest.parent() else { return dest.to_path_buf() };
    let base = match media.kind {
        Kind::Episode { episode, .. } => {
            // The season folder is authoritative: the filename may not give a season.
            let season = name_of(folder).to_lowercase();
            let season = season.strip_prefix("season").or_else(|| season.strip_prefix('s')).and_then(|n| num(n.trim(), 2));
            let (Some(season), Some(series)) = (season, folder.parent()) else { return dest.to_path_buf() };
            format!("{} - S{season:02}E{episode:02}", name_of(series))
        }
        Kind::Movie { .. } => name_of(folder),
        Kind::Unknown => return dest.to_path_buf(),
    };
    let language = Path::new(&name).file_stem().map(Path::new).map(ext).unwrap_or_default();
    let keep = SUBS.contains(&e.as_str()) && ["en", "eng", "tr", "tur", "hi", "hin", "ar", "ara", "es", "fr", "de"].contains(&language.as_str());
    folder.join(if keep { format!("{base}.{language}.{e}") } else { format!("{base}.{e}") })
}

/// Advice for a new series from the user's rules and the evidence. It never moves anything.
/// `rules` has lines such as "kurulus = turkish" or "somegroup = other".
pub fn suggest(name: &str, audio: &[String], online: Option<bool>, rules: &str) -> String {
    let words = normalize(name);
    for line in rules.lines().filter(|l| !l.trim_start().starts_with('#')) {
        let Some((text, category)) = line.split_once('=') else { continue };
        let (text, category) = (normalize(text), category.trim().to_lowercase());
        if !text.is_empty() && words.contains(&text) && (category == "turkish" || category == "other") {
            let label = if category == "turkish" { "Turkish" } else { "Other" };
            return format!("SUGGESTION  {label} series (100%): your rule for '{text}'");
        }
    }
    let (mut score, mut why) = (0, Vec::new());
    if online == Some(true) { score += 60; why.push("online match is Turkish"); }
    if audio.iter().any(|a| a == "tur" || a == "tr") { score += 30; why.push("audio is Turkish"); }
    let marked = words.split(' ').any(|w| ["bolum", "sezon", "turkish"].contains(&w)) || name.contains(['ı', 'ş', 'ğ', 'İ']);
    if marked { score += 20; why.push("filename uses Turkish words"); }
    match (score, online) {
        (0, Some(false)) => "SUGGESTION  Other series (60%): online match is not Turkish".into(),
        (0, _) => "NOTE        no evidence for either category".into(),
        (_, Some(false)) => format!("NOTE        evidence disagrees: {}, but the online match is not Turkish", why.join(", ")),
        _ => format!("SUGGESTION  Turkish series ({}%): {}", score.min(95), why.join(", ")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn turkish_names_and_suggestions() {
        for (n, s) in [("Yeralti.28.Bölüm.1080p.mkv", None), ("Yeralti Bolum 28.mkv", None),
            ("Yeralti.1.Sezon.28.Bolum.mkv", Some(1)), ("Yeralti Sezon 1 Bölüm 28.mkv", Some(1))] {
            let m = parse(n);
            assert_eq!((m.title.as_str(), m.kind), ("Yeralti", Kind::Episode { season: s, episode: 28 }), "{n}");
        }
        let tur = vec!["tur".to_string()];
        assert!(suggest("X.3.Bolum.mkv", &tur, None, "").starts_with("SUGGESTION  Turkish series (50%)"));
        assert!(suggest("X.S01E01.mkv", &tur, Some(false), "").starts_with("NOTE"));
        assert!(suggest("X.S01E01.mkv", &[], Some(false), "").contains("Other"));
        assert!(suggest("X.S01E01.GRP.mkv", &tur, None, "# c\ngrp = other").contains("Other series (100%)"));
    }

    #[test]
    fn tidy_names() {
        let t = |p: &str| tidy(Path::new(p));
        assert_eq!(t("tv/NMD/S01/NMD.E05.1080p.mkv"), Path::new("tv/NMD/S01/NMD - S01E05.mkv"));
        assert_eq!(t("mm/Film (2020)/Film.2020.x265.en.srt"), Path::new("mm/Film (2020)/Film (2020).en.srt"));
        assert_eq!(t("mm/Film (2020)/Film.2020.HEVC.mkv"), Path::new("mm/Film (2020)/Film (2020).mkv"));
    }

    #[test]
    fn parsing() {
        let ep = |n: &str| parse(n).kind;
        assert_eq!(ep("NMD.S01E06.1080p.mkv"), Kind::Episode { season: Some(1), episode: 6 });
        assert_eq!(ep("Series.2x05.mkv"), Kind::Episode { season: Some(2), episode: 5 });
        assert_eq!(ep("Series.Season.01.Episode.05.mkv"), Kind::Episode { season: Some(1), episode: 5 });
        assert_eq!(ep("Series.E05.mkv"), Kind::Episode { season: None, episode: 5 });
        assert_eq!(ep("Series.S01E01-E02.mkv"), Kind::Unknown);
        let m = parse("Blade.Runner.2049.2017.1080p.mkv");
        assert_eq!((m.title.as_str(), m.year), ("Blade Runner 2049", Some(2017)));
        assert_eq!(parse("Movie.2020.1920x1080.mkv").kind, Kind::Movie { year: 2020 });
    }

    #[test]
    fn planning() {
        let root = std::env::temp_dir().join(format!("mf-test-{}", std::process::id()));
        let libs = Libraries { movies: root.join("mm"), turkish: root.join("tv"), other: root.join("mtv"), more_series: vec![], more_movies: vec![] };
        for d in ["mm/Interstellar (2014)", "tv", "mtv/NMD/S01"] { fs::create_dir_all(root.join(d)).unwrap(); }
        let go = |n: &str| plan(Path::new(n), &libs).unwrap();
        assert_eq!(go("NMD.S01E06.mkv"), Plan::Move(libs.other.join("NMD/S01/NMD.S01E06.mkv")));
        assert_eq!(go("NMD.S02E01.srt"), Plan::Move(libs.other.join("NMD/S02/NMD.S02E01.srt")));
        assert_eq!(go("Interstellar.2014.mkv"), Plan::Move(libs.movies.join("Interstellar (2014)/Interstellar.2014.mkv")));
        assert_eq!(go("New.Movie.2025.mkv"), Plan::Move(libs.movies.join("New Movie (2025)/New.Movie.2025.mkv")));
        for n in ["BCV.S01E01.mkv", "BCV.zip"] { assert!(matches!(go(n), Plan::Review(_))); }
        fs::write(libs.other.join("NMD/S01/NMD.1x06.mp4"), "").unwrap();
        assert!(matches!(go("NMD.S01E06.mkv"), Plan::Duplicate(..)));
        assert_eq!(go("NMD_-_Episode_28.mp4"), Plan::Move(libs.other.join("NMD/S01/NMD_-_Episode_28.mp4")));
        fs::write(libs.other.join("NMD/S01/NMD_-_Episode_27.mp4"), "").unwrap();
        assert!(matches!(go("NMD.Episode.27.mkv"), Plan::Duplicate(..)));
        fs::create_dir(libs.other.join("NMD/S02")).unwrap();
        assert!(matches!(go("NMD.E30.mkv"), Plan::Review(_)));
        fs::create_dir_all(root.join("tv/Yeraltı")).unwrap();
        fs::create_dir_all(root.join("tv/The Last Empire/S01")).unwrap();
        assert!(matches!(go("Yeralti.S01E01.mkv"), Plan::Move(_)));
        for n in ["TLE.S01E01.mkv", "The.Last.Empir.S01E01.mkv"] {
            assert!(matches!(go(n), Plan::Review(why) if why.contains("The Last Empire")));
        }
        assert_eq!(go("x.mkv.part"), Plan::Ignore);
        fs::remove_dir_all(&root).unwrap();
        assert!(plan(Path::new("NMD.S01E06.mkv"), &libs).is_err());
    }
}
