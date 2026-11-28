//! Automatic Java runtime download (Adoptium Temurin JRE) for Windows x64.

use bodever_core::install::Http;
use std::fs;
use std::path::{Path, PathBuf};

fn find_java_exe(dir: &Path) -> Option<PathBuf> {
    let direct = dir.join("bin").join("java.exe");
    if direct.is_file() {
        return Some(direct);
    }
    for entry in fs::read_dir(dir).ok()?.flatten() {
        let p = entry.path().join("bin").join("java.exe");
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

/// Returns the path of `java.exe` for the given major version, downloading it first if needed.
pub fn ensure_java(http: &dyn Http, root: &Path, major: u32, say: &dyn Fn(&str)) -> Result<PathBuf, String> {
    if !cfg!(all(windows, target_arch = "x86_64")) {
        return Err("automatic Java download is only implemented for Windows x64".into());
    }
    let dir = root.join("runtime").join(format!("java-{major}"));
    if let Some(p) = find_java_exe(&dir) {
        return Ok(p);
    }
    say(&format!("Downloading Java {major} (Eclipse Temurin JRE)..."));
    let url = format!("https://api.adoptium.net/v3/binary/latest/{major}/ga/windows/x64/jre/hotspot/normal/eclipse");
    let data = http.get(&url)?;
    say("Extracting Java...");
    let tmp = root.join("runtime").join(format!("java-{major}.tmp"));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).map_err(|e| e.to_string())?;
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(data)).map_err(|e| format!("bad Java archive: {e}"))?;
    archive.extract(&tmp).map_err(|e| format!("cannot extract Java: {e}"))?;
    let _ = fs::remove_dir_all(&dir);
    fs::rename(&tmp, &dir).map_err(|e| e.to_string())?;
    find_java_exe(&dir).ok_or_else(|| "java.exe not found in the downloaded archive".to_string())
}
