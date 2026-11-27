//! Download planning and verified downloading. Networking sits behind the `Http` trait so the
//! Android build can plug in its own HTTP client (the desktop dev build shells out to `curl`).

use crate::hash::sha1_hex;
use crate::json::Json;
use crate::launch::LaunchCtx;
use crate::version::{rules_allow, Version};
use std::fs;
use std::path::{Path, PathBuf};

pub trait Http {
    fn get(&self, url: &str) -> Result<Vec<u8>, String>;
}

/// Development-only HTTP using the system `curl` (not available on Android).
pub struct CurlHttp;

impl Http for CurlHttp {
    fn get(&self, url: &str) -> Result<Vec<u8>, String> {
        let out = std::process::Command::new("curl")
            .args(["-fsSL", "--retry", "3", url])
            .output()
            .map_err(|e| format!("cannot run curl: {e}"))?;
        if out.status.success() {
            Ok(out.stdout)
        } else {
            Err(format!("download failed for {url}: {}", String::from_utf8_lossy(&out.stderr).trim()))
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Download {
    pub url: String,
    pub dest: PathBuf,
    pub sha1: Option<String>,
}

/// Client jar + libraries that apply to this environment.
pub fn plan_downloads(v: &Version, ctx: &LaunchCtx) -> Vec<Download> {
    let mut out = Vec::new();
    if let Some(url) = &v.client_url {
        out.push(Download { url: url.clone(), dest: ctx.client_jar.clone(), sha1: v.client_sha1.clone() });
    }
    for l in v.libraries.iter().filter(|l| rules_allow(&l.rules, &ctx.env)) {
        out.push(Download {
            url: l.url.clone(),
            dest: ctx.libraries_dir.join(&l.path),
            sha1: l.sha1.clone(),
        });
    }
    out
}

pub fn asset_index_download(v: &Version, ctx: &LaunchCtx) -> Option<Download> {
    Some(Download {
        url: v.asset_index_url.clone()?,
        dest: ctx.assets_dir.join("indexes").join(format!("{}.json", v.assets_id)),
        sha1: v.asset_index_sha1.clone(),
    })
}

/// Asset objects listed in an asset index: `objects/<first 2 hash chars>/<hash>`.
pub fn plan_assets(index: &Json, ctx: &LaunchCtx) -> Result<Vec<Download>, String> {
    let objs = index.get("objects").and_then(Json::as_obj).ok_or("asset index has no objects")?;
    let mut out = Vec::with_capacity(objs.len());
    for (_, o) in objs {
        let hash = o.str_at("hash").ok_or("asset without hash")?;
        if hash.len() < 2 {
            return Err(format!("bad asset hash {hash}"));
        }
        out.push(Download {
            url: format!("https://resources.download.minecraft.net/{}/{}", &hash[..2], hash),
            dest: ctx.assets_dir.join("objects").join(&hash[..2]).join(hash),
            sha1: Some(hash.to_string()),
        });
    }
    Ok(out)
}

fn file_ok(path: &Path, sha1: &Option<String>) -> bool {
    match (fs::read(path), sha1) {
        (Ok(_), None) => true,
        (Ok(data), Some(h)) => sha1_hex(&data).eq_ignore_ascii_case(h),
        _ => false,
    }
}

/// Download `d` unless a file with the right SHA-1 is already present. Returns true if it downloaded.
pub fn ensure(http: &dyn Http, d: &Download) -> Result<bool, String> {
    if file_ok(&d.dest, &d.sha1) {
        return Ok(false);
    }
    let data = http.get(&d.url)?;
    if let Some(h) = &d.sha1 {
        let got = sha1_hex(&data);
        if !got.eq_ignore_ascii_case(h) {
            return Err(format!("sha1 mismatch for {}: expected {h}, got {got}", d.url));
        }
    }
    if let Some(parent) = d.dest.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    // Write to a temp name first so an interrupted download never leaves a corrupt "valid-looking" file.
    let mut tmp_name = d.dest.clone().into_os_string();
    tmp_name.push(".part");
    let tmp = PathBuf::from(tmp_name);
    fs::write(&tmp, &data).map_err(|e| e.to_string())?;
    fs::rename(&tmp, &d.dest).map_err(|e| e.to_string())?;
    Ok(true)
}
