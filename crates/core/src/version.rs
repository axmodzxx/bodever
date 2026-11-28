//! Parsing of Mojang version JSON and Fabric profile JSON, rule evaluation, and merging.

use crate::json::Json;

#[derive(Debug, Clone)]
pub struct Env {
    /// Mojang OS name: "linux", "windows" or "osx". Android uses "linux".
    pub os: String,
    /// e.g. "x86", "arm64"; matched literally against a rule's `os.arch`.
    pub arch: String,
    pub features: Vec<String>,
}

impl Env {
    /// Environment of the machine we are running on (Windows/macOS/Linux/Android(=linux)).
    pub fn host() -> Self {
        let os = if cfg!(windows) {
            "windows"
        } else if cfg!(target_os = "macos") {
            "osx"
        } else {
            "linux"
        };
        // Mojang rules only ever name "x86" (32-bit) and "arm64"; 64-bit x86 matches neither.
        let arch = match std::env::consts::ARCH {
            "aarch64" => "arm64",
            "x86" => "x86",
            _ => "x86_64",
        };
        Env { os: os.into(), arch: arch.into(), features: vec![] }
    }

    pub fn android(arch: &str) -> Self {
        Env { os: "linux".into(), arch: arch.into(), features: vec![] }
    }
}

#[derive(Debug, Clone, Default)]
pub struct Rule {
    pub allow: bool,
    pub os_name: Option<String>,
    pub os_arch: Option<String>,
    pub features: Vec<(String, bool)>,
}

impl Rule {
    fn matches(&self, env: &Env) -> bool {
        if self.os_name.as_ref().is_some_and(|n| n != &env.os) {
            return false;
        }
        if self.os_arch.as_ref().is_some_and(|a| a != &env.arch) {
            return false;
        }
        self.features.iter().all(|(f, want)| env.features.iter().any(|x| x == f) == *want)
    }
}

/// Mojang semantics: no rules => allowed; otherwise start denied and the last matching rule wins.
pub fn rules_allow(rules: &[Rule], env: &Env) -> bool {
    if rules.is_empty() {
        return true;
    }
    let mut allowed = false;
    for r in rules {
        if r.matches(env) {
            allowed = r.allow;
        }
    }
    allowed
}

fn parse_rules(j: Option<&Json>) -> Vec<Rule> {
    let mut out = Vec::new();
    for r in j.and_then(Json::as_arr).unwrap_or(&[]) {
        let mut rule = Rule { allow: r.str_at("action") == Some("allow"), ..Default::default() };
        if let Some(os) = r.get("os") {
            rule.os_name = os.str_at("name").map(String::from);
            rule.os_arch = os.str_at("arch").map(String::from);
        }
        if let Some(f) = r.get("features").and_then(Json::as_obj) {
            rule.features = f.iter().map(|(k, v)| (k.clone(), v.as_bool().unwrap_or(false))).collect();
        }
        out.push(rule);
    }
    out
}

#[derive(Debug, Clone)]
pub struct Library {
    pub name: String,
    /// Path relative to the libraries directory.
    pub path: String,
    pub url: String,
    pub sha1: Option<String>,
    pub rules: Vec<Rule>,
}

/// `group:artifact:version[:classifier][@ext]` -> `group/as/path/artifact/version/artifact-version[-classifier].ext`
pub fn maven_path(name: &str) -> Result<String, String> {
    let (coords, ext) = name.split_once('@').unwrap_or((name, "jar"));
    let p: Vec<&str> = coords.split(':').collect();
    if p.len() < 3 {
        return Err(format!("bad maven coordinate: {}", name));
    }
    let (g, a, v) = (p[0].replace('.', "/"), p[1], p[2]);
    let cls = p.get(3).map(|c| format!("-{}", c)).unwrap_or_default();
    Ok(format!("{g}/{a}/{v}/{a}-{v}{cls}.{ext}"))
}

impl Library {
    fn parse(j: &Json) -> Result<Library, String> {
        let name = j.str_at("name").ok_or("library without name")?.to_string();
        let rules = parse_rules(j.get("rules"));
        if let Some(art) = j.get("downloads").and_then(|d| d.get("artifact")) {
            return Ok(Library {
                path: art.str_at("path").map(String::from).map(Ok).unwrap_or_else(|| maven_path(&name))?,
                url: art.str_at("url").unwrap_or_default().to_string(),
                sha1: art.str_at("sha1").map(String::from),
                name,
                rules,
            });
        }
        // Fabric-style: only a name and an optional maven base url.
        let base = j.str_at("url").unwrap_or("https://libraries.minecraft.net/");
        let path = maven_path(&name)?;
        let url = format!("{}{}{}", base, if base.ends_with('/') { "" } else { "/" }, path);
        Ok(Library { name, path, url, sha1: j.str_at("sha1").map(String::from), rules })
    }

    /// `group:artifact[:classifier]` without version, used to let child libraries override parents.
    fn key(&self) -> String {
        let base = self.name.split('@').next().unwrap_or(&self.name);
        let mut p: Vec<&str> = base.split(':').collect();
        if p.len() >= 3 {
            p.remove(2);
        }
        p.join(":")
    }
}

#[derive(Debug, Clone)]
pub struct ArgPart {
    pub rules: Vec<Rule>,
    pub values: Vec<String>,
}

fn parse_args(j: Option<&Json>) -> Vec<ArgPart> {
    let mut out = Vec::new();
    for a in j.and_then(Json::as_arr).unwrap_or(&[]) {
        match a {
            Json::Str(s) => out.push(ArgPart { rules: vec![], values: vec![s.clone()] }),
            Json::Obj(_) => {
                let values = match a.get("value") {
                    Some(Json::Str(s)) => vec![s.clone()],
                    Some(Json::Arr(v)) => v.iter().filter_map(|x| x.as_str().map(String::from)).collect(),
                    _ => vec![],
                };
                out.push(ArgPart { rules: parse_rules(a.get("rules")), values });
            }
            _ => {}
        }
    }
    out
}

#[derive(Debug, Clone)]
pub struct Version {
    pub id: String,
    /// Version whose folder holds the client jar (the vanilla parent for Fabric, else `id`).
    pub jar_id: String,
    pub inherits_from: Option<String>,
    pub main_class: String,
    pub assets_id: String,
    pub asset_index_url: Option<String>,
    pub asset_index_sha1: Option<String>,
    pub client_url: Option<String>,
    pub client_sha1: Option<String>,
    pub java_major: Option<u32>,
    pub libraries: Vec<Library>,
    pub jvm_args: Vec<ArgPart>,
    pub game_args: Vec<ArgPart>,
}

impl Version {
    pub fn parse(j: &Json) -> Result<Version, String> {
        let mut libraries = Vec::new();
        for l in j.get("libraries").and_then(Json::as_arr).unwrap_or(&[]) {
            libraries.push(Library::parse(l)?);
        }
        let mut game_args = parse_args(j.get("arguments").and_then(|a| a.get("game")));
        if let Some(legacy) = j.str_at("minecraftArguments") {
            game_args.extend(
                legacy.split_whitespace().map(|s| ArgPart { rules: vec![], values: vec![s.to_string()] }),
            );
        }
        let idx = j.get("assetIndex");
        let client = j.get("downloads").and_then(|d| d.get("client"));
        let id = j.str_at("id").ok_or("version without id")?.to_string();
        Ok(Version {
            jar_id: j.str_at("jar").or(j.str_at("inheritsFrom")).unwrap_or(&id).to_string(),
            id,
            inherits_from: j.str_at("inheritsFrom").map(String::from),
            main_class: j.str_at("mainClass").unwrap_or_default().to_string(),
            assets_id: idx
                .and_then(|i| i.str_at("id"))
                .or_else(|| j.str_at("assets"))
                .unwrap_or("legacy")
                .to_string(),
            asset_index_url: idx.and_then(|i| i.str_at("url")).map(String::from),
            asset_index_sha1: idx.and_then(|i| i.str_at("sha1")).map(String::from),
            client_url: client.and_then(|c| c.str_at("url")).map(String::from),
            client_sha1: client.and_then(|c| c.str_at("sha1")).map(String::from),
            java_major: j.get("javaVersion").and_then(|v| v.get("majorVersion")).and_then(Json::as_u64).map(|n| n as u32),
            libraries,
            jvm_args: parse_args(j.get("arguments").and_then(|a| a.get("jvm"))),
            game_args,
        })
    }

    /// Overlay `child` (e.g. a Fabric profile) on top of `self` (vanilla).
    /// The child's main class wins, its libraries come first (and replace same-artifact parents),
    /// and its arguments are appended.
    pub fn merge(&self, child: &Version) -> Version {
        let mut libs = child.libraries.clone();
        let child_keys: Vec<String> = libs.iter().map(Library::key).collect();
        libs.extend(self.libraries.iter().filter(|l| !child_keys.contains(&l.key())).cloned());
        let mut jvm = self.jvm_args.clone();
        jvm.extend(child.jvm_args.iter().cloned());
        let mut game = self.game_args.clone();
        game.extend(child.game_args.iter().cloned());
        Version {
            id: child.id.clone(),
            jar_id: self.jar_id.clone(),
            inherits_from: None,
            main_class: if child.main_class.is_empty() { self.main_class.clone() } else { child.main_class.clone() },
            assets_id: self.assets_id.clone(),
            asset_index_url: self.asset_index_url.clone(),
            asset_index_sha1: self.asset_index_sha1.clone(),
            client_url: self.client_url.clone(),
            client_sha1: self.client_sha1.clone(),
            java_major: child.java_major.or(self.java_major),
            libraries: libs,
            jvm_args: jvm,
            game_args: game,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maven_paths() {
        assert_eq!(
            maven_path("org.ow2.asm:asm:9.9").unwrap(),
            "org/ow2/asm/asm/9.9/asm-9.9.jar"
        );
        assert_eq!(
            maven_path("org.lwjgl:lwjgl:3.3.3:natives-linux-arm64").unwrap(),
            "org/lwjgl/lwjgl/3.3.3/lwjgl-3.3.3-natives-linux-arm64.jar"
        );
        assert!(maven_path("broken").is_err());
    }

    #[test]
    fn rule_semantics() {
        let env = Env::android("arm64");
        let linux_only = vec![Rule { allow: true, os_name: Some("linux".into()), ..Default::default() }];
        let not_linux = vec![
            Rule { allow: true, ..Default::default() },
            Rule { allow: false, os_name: Some("linux".into()), ..Default::default() },
        ];
        let arm_only = vec![Rule { allow: true, os_arch: Some("arm64".into()), ..Default::default() }];
        let x86_only = vec![Rule { allow: true, os_arch: Some("x86".into()), ..Default::default() }];
        assert!(rules_allow(&[], &env));
        assert!(rules_allow(&linux_only, &env));
        assert!(!rules_allow(&not_linux, &env));
        assert!(rules_allow(&arm_only, &env));
        assert!(!rules_allow(&x86_only, &env));
    }
}
