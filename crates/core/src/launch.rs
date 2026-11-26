//! Building the JVM command line for a resolved `Version`.

use crate::version::{rules_allow, ArgPart, Env, Version};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct LaunchCtx {
    pub env: Env,
    pub game_dir: PathBuf,
    pub libraries_dir: PathBuf,
    pub assets_dir: PathBuf,
    pub natives_dir: PathBuf,
    pub client_jar: PathBuf,
    pub username: String,
    pub uuid: String,
    pub access_token: String,
    pub user_type: String,
    pub version_name: String,
    pub version_type: String,
    pub width: u32,
    pub height: u32,
}

impl LaunchCtx {
    /// Standard layout: `<root>/{libraries,assets,versions/<id>/<id>.jar,instances/<id>}`.
    pub fn offline(root: &Path, version_id: &str, jar_id: &str, username: &str, uuid: &str, env: Env) -> Self {
        LaunchCtx {
            env,
            game_dir: root.join("instances").join(version_id),
            libraries_dir: root.join("libraries"),
            assets_dir: root.join("assets"),
            natives_dir: root.join("versions").join(version_id).join("natives"),
            client_jar: root.join("versions").join(jar_id).join(format!("{jar_id}.jar")),
            username: username.into(),
            uuid: uuid.into(),
            access_token: "0".into(),
            user_type: "legacy".into(),
            version_name: version_id.into(),
            version_type: "release".into(),
            width: 854,
            height: 480,
        }
    }
}

pub fn classpath(v: &Version, ctx: &LaunchCtx) -> String {
    let sep = if ctx.env.os == "windows" { ";" } else { ":" };
    let mut seen: Vec<&str> = Vec::new();
    let mut parts: Vec<String> = Vec::new();
    for l in v.libraries.iter().filter(|l| rules_allow(&l.rules, &ctx.env)) {
        if seen.contains(&l.path.as_str()) {
            continue;
        }
        seen.push(&l.path);
        parts.push(ctx.libraries_dir.join(&l.path).to_string_lossy().into_owned());
    }
    parts.push(ctx.client_jar.to_string_lossy().into_owned());
    parts.join(sep)
}

fn expand(parts: &[ArgPart], env: &Env, vars: &[(&str, String)]) -> Vec<String> {
    let mut out = Vec::new();
    for p in parts.iter().filter(|p| rules_allow(&p.rules, env)) {
        for val in &p.values {
            let mut s = val.clone();
            for (k, v) in vars {
                s = s.replace(&format!("${{{k}}}"), v);
            }
            out.push(s);
        }
    }
    out
}

/// Returns the arguments to pass to the `java` binary: JVM args, main class, game args.
pub fn build_args(v: &Version, ctx: &LaunchCtx) -> Vec<String> {
    let p = |x: &Path| x.to_string_lossy().into_owned();
    let vars: Vec<(&str, String)> = vec![
        ("auth_player_name", ctx.username.clone()),
        ("auth_uuid", ctx.uuid.clone()),
        ("auth_access_token", ctx.access_token.clone()),
        ("auth_xuid", "0".into()),
        ("clientid", "0".into()),
        ("user_type", ctx.user_type.clone()),
        ("user_properties", "{}".into()),
        ("version_name", ctx.version_name.clone()),
        ("version_type", ctx.version_type.clone()),
        ("game_directory", p(&ctx.game_dir)),
        ("assets_root", p(&ctx.assets_dir)),
        ("game_assets", p(&ctx.assets_dir)),
        ("assets_index_name", v.assets_id.clone()),
        ("natives_directory", p(&ctx.natives_dir)),
        ("library_directory", p(&ctx.libraries_dir)),
        ("classpath_separator", if ctx.env.os == "windows" { ";".into() } else { ":".into() }),
        ("launcher_name", "bodever".into()),
        ("launcher_version", env!("CARGO_PKG_VERSION").into()),
        ("classpath", classpath(v, ctx)),
        ("resolution_width", ctx.width.to_string()),
        ("resolution_height", ctx.height.to_string()),
    ];
    let mut args = expand(&v.jvm_args, &ctx.env, &vars);
    if v.jvm_args.is_empty() {
        // Legacy version JSON without an `arguments.jvm` section.
        args.push(format!("-Djava.library.path={}", p(&ctx.natives_dir)));
        args.push("-cp".into());
        args.push(classpath(v, ctx));
    }
    args.push(v.main_class.clone());
    args.extend(expand(&v.game_args, &ctx.env, &vars));
    args
}
