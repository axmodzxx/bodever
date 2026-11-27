//! Mojang version manifest and Fabric meta API helpers (pure parsing, no networking).

use crate::json::Json;

pub const MANIFEST_URL: &str = "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json";

#[derive(Debug, Clone)]
pub struct ManifestEntry {
    pub id: String,
    pub kind: String,
    pub url: String,
    pub sha1: String,
}

#[derive(Debug, Clone)]
pub struct Manifest {
    pub latest_release: String,
    pub latest_snapshot: String,
    pub versions: Vec<ManifestEntry>,
}

impl Manifest {
    pub fn parse(text: &str) -> Result<Manifest, String> {
        let j = Json::parse(text)?;
        let latest = j.get("latest").ok_or("manifest has no `latest`")?;
        let mut versions = Vec::new();
        for v in j.get("versions").and_then(Json::as_arr).ok_or("manifest has no `versions`")? {
            versions.push(ManifestEntry {
                id: v.str_at("id").ok_or("manifest entry without id")?.to_string(),
                kind: v.str_at("type").unwrap_or("").to_string(),
                url: v.str_at("url").ok_or("manifest entry without url")?.to_string(),
                sha1: v.str_at("sha1").unwrap_or("").to_string(),
            });
        }
        Ok(Manifest {
            latest_release: latest.str_at("release").unwrap_or("").to_string(),
            latest_snapshot: latest.str_at("snapshot").unwrap_or("").to_string(),
            versions,
        })
    }

    pub fn find(&self, id: &str) -> Option<&ManifestEntry> {
        self.versions.iter().find(|v| v.id == id)
    }
}

pub fn fabric_loaders_url(mc: &str) -> String {
    format!("https://meta.fabricmc.net/v2/versions/loader/{mc}")
}

pub fn fabric_profile_url(mc: &str, loader: &str) -> String {
    format!("https://meta.fabricmc.net/v2/versions/loader/{mc}/{loader}/profile/json")
}

/// From the `/v2/versions/loader/<mc>` response (newest first), pick the newest *stable* loader,
/// falling back to the newest of any kind.
pub fn pick_fabric_loader(text: &str) -> Result<String, String> {
    let j = Json::parse(text)?;
    let list = j.as_arr().ok_or("fabric loader list is not an array")?;
    let version_of = |e: &Json| e.get("loader").and_then(|l| l.str_at("version")).map(String::from);
    let stable = list
        .iter()
        .find(|e| e.get("loader").and_then(|l| l.get("stable")).and_then(Json::as_bool) == Some(true))
        .and_then(version_of);
    stable.or_else(|| list.first().and_then(version_of)).ok_or_else(|| "no Fabric loader available for this Minecraft version".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifest_roundtrip() {
        let m = Manifest::parse(
            r#"{"latest":{"release":"1.21.11","snapshot":"26.1-snap"},"versions":[
            {"id":"1.21.11","type":"release","url":"https://x/1.json","sha1":"ab"},
            {"id":"1.21.10","type":"release","url":"https://x/2.json","sha1":"cd"}]}"#,
        )
        .unwrap();
        assert_eq!(m.latest_release, "1.21.11");
        assert_eq!(m.find("1.21.10").unwrap().url, "https://x/2.json");
        assert!(m.find("0.0").is_none());
    }

    #[test]
    fn picks_newest_stable_loader() {
        let t = r#"[{"loader":{"version":"0.18.0-beta.1","stable":false}},{"loader":{"version":"0.17.2","stable":true}},{"loader":{"version":"0.17.1","stable":true}}]"#;
        assert_eq!(pick_fabric_loader(t).unwrap(), "0.17.2");
        let only_unstable = r#"[{"loader":{"version":"0.18.0-beta.1","stable":false}}]"#;
        assert_eq!(pick_fabric_loader(only_unstable).unwrap(), "0.18.0-beta.1");
        assert!(pick_fabric_loader("[]").is_err());
    }

    #[test]
    fn urls() {
        assert_eq!(
            fabric_profile_url("1.21.11", "0.17.2"),
            "https://meta.fabricmc.net/v2/versions/loader/1.21.11/0.17.2/profile/json"
        );
    }
}
