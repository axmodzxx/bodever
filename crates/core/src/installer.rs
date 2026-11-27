//! High-level install: manifest -> version JSON (+ Fabric) -> client jar, libraries, assets.

use crate::auth::OfflineAccount;
use crate::install::{asset_index_download, ensure, plan_assets, plan_downloads, Download, Http};
use crate::json::Json;
use crate::launch::LaunchCtx;
use crate::meta::{fabric_loaders_url, fabric_profile_url, pick_fabric_loader, Manifest, MANIFEST_URL};
use crate::parse_fabric;
use crate::parse_version;
use crate::version::{Env, Version};
use std::collections::HashSet;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

pub struct Installed {
    pub version: Version,
    pub ctx: LaunchCtx,
    pub files_total: usize,
    pub files_downloaded: usize,
}

fn utf8(b: Vec<u8>) -> Result<String, String> {
    String::from_utf8(b).map_err(|e| format!("response is not valid UTF-8: {e}"))
}

/// Download every job (skipping files that already verify) using `threads` workers.
/// Returns how many files were actually fetched. Stops at the first error.
pub fn ensure_all(
    http: &(dyn Http + Sync),
    jobs: &[Download],
    threads: usize,
    on_progress: &(dyn Fn(usize, usize) + Sync),
) -> Result<usize, String> {
    let mut seen = HashSet::new();
    let jobs: Vec<&Download> = jobs.iter().filter(|d| seen.insert(d.dest.clone())).collect();
    let total = jobs.len();
    let next = AtomicUsize::new(0);
    let done = AtomicUsize::new(0);
    let fetched = AtomicUsize::new(0);
    let error: Mutex<Option<String>> = Mutex::new(None);
    std::thread::scope(|s| {
        for _ in 0..threads.max(1) {
            s.spawn(|| loop {
                if error.lock().unwrap().is_some() {
                    return;
                }
                let i = next.fetch_add(1, Ordering::SeqCst);
                let Some(job) = jobs.get(i) else { return };
                match ensure(http, job) {
                    Ok(true) => {
                        fetched.fetch_add(1, Ordering::SeqCst);
                    }
                    Ok(false) => {}
                    Err(e) => {
                        error.lock().unwrap().get_or_insert(e);
                        return;
                    }
                }
                let d = done.fetch_add(1, Ordering::SeqCst) + 1;
                if d % 50 == 0 || d == total {
                    on_progress(d, total);
                }
            });
        }
    });
    match error.into_inner().unwrap() {
        Some(e) => Err(e),
        None => Ok(fetched.into_inner()),
    }
}

#[allow(clippy::too_many_arguments)]
/// Install `mc_id` (optionally with the newest stable Fabric loader) under `root`.
pub fn install_version(
    http: &(dyn Http + Sync),
    root: &Path,
    mc_id: &str,
    fabric: bool,
    env: Env,
    username: &str,
    threads: usize,
    say: &(dyn Fn(&str) + Sync),
) -> Result<Installed, String> {
    say("Fetching Mojang version manifest...");
    let manifest = Manifest::parse(&utf8(http.get(MANIFEST_URL)?)?)?;
    let entry = manifest.find(mc_id).ok_or_else(|| format!("Minecraft version {mc_id} not found in manifest"))?;

    let vanilla_path = root.join("versions").join(&entry.id).join(format!("{}.json", entry.id));
    let sha1 = if entry.sha1.is_empty() { None } else { Some(entry.sha1.clone()) };
    ensure(http, &Download { url: entry.url.clone(), dest: vanilla_path.clone(), sha1 })?;
    let vanilla_text = std::fs::read_to_string(&vanilla_path).map_err(|e| e.to_string())?;

    let version = if fabric {
        say("Resolving Fabric loader...");
        let loader = pick_fabric_loader(&utf8(http.get(&fabric_loaders_url(mc_id))?)?)?;
        say(&format!("Using Fabric loader {loader}"));
        let profile_text = utf8(http.get(&fabric_profile_url(mc_id, &loader))?)?;
        let merged = parse_fabric(&vanilla_text, &profile_text)?;
        let p = root.join("versions").join(&merged.id).join(format!("{}.json", merged.id));
        std::fs::create_dir_all(p.parent().unwrap()).map_err(|e| e.to_string())?;
        std::fs::write(&p, &profile_text).map_err(|e| e.to_string())?;
        merged
    } else {
        parse_version(&vanilla_text)?
    };

    let acc = OfflineAccount::new(username)?;
    let ctx = LaunchCtx::offline(root, &version.id, &version.jar_id, &acc.username, &acc.uuid, env);

    let mut jobs = plan_downloads(&version, &ctx);
    say(&format!("Game files: {} (client + libraries)", jobs.len()));
    if let Some(idx) = asset_index_download(&version, &ctx) {
        ensure(http, &idx)?;
        let text = std::fs::read_to_string(&idx.dest).map_err(|e| e.to_string())?;
        jobs.extend(plan_assets(&Json::parse(&text)?, &ctx)?);
    }
    say("Downloading and verifying files...");
    let progress = |d: usize, t: usize| say(&format!("  {d}/{t} files"));
    let files_downloaded = ensure_all(http, &jobs, threads, &progress)?;
    let files_total = jobs.iter().map(|d| &d.dest).collect::<HashSet<_>>().len();
    Ok(Installed { version, ctx, files_total, files_downloaded })
}
