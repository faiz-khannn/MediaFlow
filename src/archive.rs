//! Lists and extracts archives with the 7-Zip command line. No shell is involved.
use std::{io, path::{Path, PathBuf}, process::{Command, Stdio}};

fn ext(p: &Path) -> String { p.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase() }
pub fn is_archive(p: &Path) -> bool { ["zip", "rar", "7z"].contains(&ext(p).as_str()) }
pub fn is_media(p: &Path) -> bool {
    ["mkv","mp4","avi","mov","wmv","m4v","ts","mpg","mpeg","webm","srt","ass","ssa","sub","idx","vtt"].contains(&ext(p).as_str())
}
/// Second and later volumes of a split RAR are read through the first one.
pub fn is_continuation(p: &Path) -> bool {
    let stem = p.file_stem().unwrap_or_default().to_string_lossy().to_lowercase();
    stem.rsplit_once(".part").and_then(|(_, n)| n.parse::<u32>().ok()).map_or(false, |n| n > 1)
}
fn safe(entry: &str) -> bool {
    !entry.starts_with(['/', '\\']) && !entry.contains(':') && !entry.split(['/', '\\']).any(|c| c == "..")
}

fn run(args: &[&str], password: &str, archive: &Path, out: Option<&Path>) -> io::Result<String> {
    let installed = PathBuf::from(r"C:\Program Files\7-Zip\7z.exe");
    let mut c = Command::new(if installed.exists() { installed } else { "7z".into() });
    c.args(args).arg(format!("-p{password}")).stdin(Stdio::null());
    if let Some(dir) = out {
        let mut o = std::ffi::OsString::from("-o");
        o.push(dir);
        c.arg(o);
    }
    let r = c.arg("--").arg(archive).output()
        .map_err(|e| io::Error::other(format!("cannot run 7-Zip (is it installed?): {e}")))?;
    if !r.status.success() {
        return Err(io::Error::other("7-Zip failed: wrong password, damaged archive or disk full"));
    }
    Ok(String::from_utf8_lossy(&r.stdout).into_owned())
}

/// File entries in the archive. The whole archive is rejected if any entry is unsafe.
pub fn list(archive: &Path, password: &str) -> io::Result<Vec<String>> {
    let text = run(&["l", "-slt", "-ba", "-sccUTF-8"], password, archive, None)?.replace('\r', "");
    let mut files = Vec::new();
    for block in text.split("\n\n") {
        let get = |k: &str| block.lines().find_map(|l| l.strip_prefix(k));
        let Some(path) = get("Path = ") else { continue };
        let link = get("Symbolic Link = ").map_or(false, |v| !v.is_empty());
        if !safe(path) || link { return Err(io::Error::other(format!("unsafe entry: {path}"))); }
        let folder = get("Folder = ") == Some("+") || get("Attributes = ").map_or(false, |a| a.starts_with('D'));
        if !folder { files.push(path.to_string()); }
    }
    Ok(files)
}

pub fn extract(archive: &Path, to: &Path, password: &str) -> io::Result<()> {
    std::fs::create_dir_all(to)?;
    if std::env::var_os("MEDIAFLOW_EVENTS").is_some() { println!("@stage\t3\tExtracting the archive"); }
    run(&["x", "-y"], password, archive, Some(to)).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_unsafe_entries() {
        for bad in ["../a.mkv", "a/../../b", "/etc/x", r"C:\x", r"..\x"] { assert!(!safe(bad), "{bad}"); }
        assert!(safe("BCV/BCV.S01E01.mkv"));
        assert!(is_continuation(Path::new("x.part2.rar")) && !is_continuation(Path::new("x.part1.rar")));
    }
}
