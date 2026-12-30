//! Optional Emby library refresh. The API key lives in Windows Credential Manager.
use std::{fs, io::Write, path::PathBuf, process::{Command, Stdio}, ptr, sync::{Arc, Mutex}, thread};
use windows_sys::Win32::Security::Credentials::{CredDeleteW, CredFree, CredReadW, CredWriteW, CREDENTIALW,
    CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC};

pub type Status = Arc<Mutex<String>>;

fn url_file() -> PathBuf {
    PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join("MediaFlow").join("emby.txt")
}

fn target(service: &str) -> Vec<u16> { format!("MediaFlow/{service}\0").encode_utf16().collect() }

pub fn read_key(service: &str) -> String {
    let mut found: *mut CREDENTIALW = ptr::null_mut();
    // The blob is copied before Windows' buffer is freed.
    unsafe {
        if CredReadW(target(service).as_ptr(), CRED_TYPE_GENERIC, 0, &mut found) == 0 { return String::new(); }
        let c = &*found;
        let bytes = if c.CredentialBlob.is_null() { &[][..] } else {
            std::slice::from_raw_parts(c.CredentialBlob, c.CredentialBlobSize as usize)
        };
        let key = String::from_utf8_lossy(bytes).into_owned();
        CredFree(found as *const _);
        key
    }
}

pub fn write_key(service: &str, key: &str) -> bool {
    let mut name = target(service);
    if key.is_empty() {
        unsafe { CredDeleteW(name.as_ptr(), CRED_TYPE_GENERIC, 0) };
        return true;
    }
    let mut blob = key.as_bytes().to_vec();
    unsafe {
        let mut c: CREDENTIALW = std::mem::zeroed();
        c.Type = CRED_TYPE_GENERIC;
        c.TargetName = name.as_mut_ptr();
        c.CredentialBlob = blob.as_mut_ptr();
        c.CredentialBlobSize = blob.len() as u32;
        c.Persist = CRED_PERSIST_LOCAL_MACHINE;
        CredWriteW(&c, 0) != 0
    }
}

/// (server address, API key)
pub fn load() -> (String, String) {
    (fs::read_to_string(url_file()).unwrap_or_default().trim().to_string(), read_key("Emby"))
}

pub fn save(url: &str, key: &str) -> Result<(), String> {
    let url = url.trim().trim_end_matches('/').trim_end_matches("/emby");
    let key = key.trim();
    let web = url.starts_with("http://") || url.starts_with("https://");
    if !url.is_empty() && (!web || url.contains(|c: char| c.is_whitespace() || c == '"' || c == '\\')) {
        return Err("The address must look like http://localhost:8096".into());
    }
    if !key.chars().all(|c| c.is_ascii_alphanumeric()) { return Err("The API key has unexpected characters".into()); }
    let file = url_file();
    if let Some(dir) = file.parent() { fs::create_dir_all(dir).map_err(|e| e.to_string())?; }
    fs::write(file, url).map_err(|e| e.to_string())?;
    if write_key("Emby", key) { Ok(()) } else { Err("Windows could not store the key".into()) }
}

/// The key goes to curl through stdin, not the command line.
fn call(url: &str, key: &str, path: &str, post: bool) -> bool {
    let mut command = Command::new("curl");
    command.args(["-sS", "--fail", "--max-time", "10", "-K", "-"]);
    if post { command.args(["-X", "POST", "-d", ""]); }
    let child = crate::system::hidden(&mut command).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
    let Ok(mut child) = child else { return false };
    let config = format!("url = \"{url}/emby{path}\"\nheader = \"X-Emby-Token: {key}\"\n");
    let sent = child.stdin.take().map_or(false, |mut i| i.write_all(config.as_bytes()).is_ok());
    child.wait().map_or(false, |s| s.success()) && sent
}

fn run(status: Status, path: &'static str, post: bool, ok: &'static str) {
    let (url, key) = load();
    if url.is_empty() || key.is_empty() { return; }
    thread::spawn(move || {
        let text = if call(&url, &key, path, post) { ok } else { "Emby did not answer: check the address and key" };
        *status.lock().unwrap() = text.to_string();
    });
}

pub fn refresh(status: Status) { run(status, "/Library/Refresh", true, "Emby library scan requested"); }
pub fn test(status: Status) { run(status, "/System/Info", false, "Emby connection works"); }
