//! Updates from the GitHub Releases page. Nothing is installed without a click.
use crate::system;
use serde_json::Value;
use std::{os::windows::process::CommandExt, path::{Path, PathBuf}, process::Command, sync::{Arc, Mutex}, thread};

/// Both are filled in by the release build on GitHub. Local builds have neither.
const REPO: Option<&str> = option_env!("GITHUB_REPOSITORY");
pub const VERSION: Option<&str> = option_env!("VERSION");

#[derive(Clone, Default, PartialEq)]
pub enum Update {
    #[default]
    Idle,
    Checking,
    Latest,
    Available { version: String, url: String, sha256: String },
    Downloading,
    Ready(PathBuf),
    Failed(String),
}

pub type Status = Arc<Mutex<Update>>;

fn numbers(version: &str) -> Option<Vec<u32>> {
    version.trim_start_matches('v').split('.').map(|n| n.parse().ok()).collect()
}

/// Reads GitHub's "latest release" answer. A download without a checksum is refused.
fn read(release: &Value, current: &str) -> Update {
    let Some(version) = release["tag_name"].as_str() else { return Update::Failed("Unexpected answer from GitHub".into()) };
    if numbers(version) <= numbers(current) { return Update::Latest; }
    let asset = release["assets"].as_array().into_iter().flatten().find(|a| a["name"] == "MediaFlow-Setup.exe");
    let url = asset.and_then(|a| a["browser_download_url"].as_str()).filter(|u| u.starts_with("https://github.com/"));
    let sha = asset.and_then(|a| a["digest"].as_str()).and_then(|d| d.strip_prefix("sha256:"));
    match (url, sha) {
        (Some(url), Some(sha)) => Update::Available { version: version.into(), url: url.into(), sha256: sha.to_lowercase() },
        _ => Update::Failed("The new release has no verifiable installer".into()),
    }
}

fn curl(args: &[&str]) -> Option<Vec<u8>> {
    let out = system::hidden(&mut Command::new("curl")).args(["-sS", "-L", "--fail", "-A", "MediaFlow"]).args(args).output().ok()?;
    out.status.success().then_some(out.stdout)
}

pub fn check(status: Status) {
    let (Some(repo), Some(current)) = (REPO, VERSION) else { return };
    *status.lock().unwrap() = Update::Checking;
    thread::spawn(move || {
        let url = format!("https://api.github.com/repos/{repo}/releases/latest");
        let found = curl(&["--max-time", "15", &url])
            .and_then(|body| serde_json::from_slice::<Value>(&body).ok())
            .map_or(Update::Failed("Could not reach the Releases page (is the repository public?)".into()), |v| read(&v, current));
        *status.lock().unwrap() = found;
    });
}

fn matches_checksum(file: &Path, sha256: &str) -> bool {
    let out = system::hidden(&mut Command::new("certutil")).arg("-hashfile").arg(file).arg("SHA256").output();
    out.map_or(false, |o| String::from_utf8_lossy(&o.stdout).lines().any(|l| l.replace(' ', "").eq_ignore_ascii_case(sha256)))
}

pub fn download(status: Status) {
    let Update::Available { url, sha256, .. } = status.lock().unwrap().clone() else { return };
    *status.lock().unwrap() = Update::Downloading;
    thread::spawn(move || {
        let file = std::env::temp_dir().join("MediaFlow-Setup.exe");
        let fetched = curl(&["-o", &file.to_string_lossy(), &url]).is_some();
        *status.lock().unwrap() = if fetched && matches_checksum(&file, &sha256) {
            Update::Ready(file)
        } else {
            let _ = std::fs::remove_file(&file);
            Update::Failed("The download failed or did not match its checksum".into())
        };
    });
}

/// Starts the installer a moment later, so this app has closed first.
pub fn install(installer: &Path) {
    let line = format!("/c ping -n 3 127.0.0.1 >nul & start \"\" \"{}\"", installer.display());
    let _ = system::hidden(&mut Command::new("cmd")).raw_arg(line).spawn();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offers_only_newer_verifiable_releases() {
        let v: Value = serde_json::from_str(r#"{"tag_name":"v0.3.10","assets":[{"name":"MediaFlow-Setup.exe",
            "browser_download_url":"https://github.com/a/b/x.exe","digest":"sha256:ABC"}]}"#).unwrap();
        assert!(matches!(read(&v, "0.3.9"), Update::Available { sha256, .. } if sha256 == "abc"));
        assert!(read(&v, "0.3.10") == Update::Latest);
        let bare: Value = serde_json::from_str(r#"{"tag_name":"v0.4.0","assets":[]}"#).unwrap();
        assert!(matches!(read(&bare, "0.3.9"), Update::Failed(_)));
    }
}
