use bodever_core::auth::OfflineAccount;
use bodever_core::install::{self, Download, Http};
use bodever_core::json::Json;
use bodever_core::launch::{build_args, classpath, LaunchCtx};
use bodever_core::parse_fabric;
use bodever_core::version::Env;
use std::path::Path;

const VANILLA: &str = include_str!("fixtures/vanilla.json");
const FABRIC: &str = include_str!("fixtures/fabric.json");

fn ctx(env: Env) -> LaunchCtx {
    let acc = OfflineAccount::new("Tester").unwrap();
    LaunchCtx::offline(Path::new("/data/bodever"), "fabric-loader-0.17.2-1.21.11", "1.21.11", &acc.username, &acc.uuid, env)
}

#[test]
fn fabric_merge_overrides_main_class_and_dedupes_asm() {
    let v = parse_fabric(VANILLA, FABRIC).unwrap();
    assert_eq!(v.main_class, "net.fabricmc.loader.impl.launch.knot.KnotClient");
    assert_eq!(v.java_major, Some(21));
    // fabric's asm 9.9 replaces vanilla's asm 9.6
    let asm: Vec<_> = v.libraries.iter().filter(|l| l.name.contains(":asm:")).collect();
    assert_eq!(asm.len(), 1);
    assert!(asm[0].name.ends_with("9.9"));
    assert_eq!(v.libraries[0].name, "net.fabricmc:fabric-loader:0.17.2");
    assert_eq!(v.libraries[0].url, "https://maven.fabricmc.net/net/fabricmc/fabric-loader/0.17.2/fabric-loader-0.17.2.jar");
}

#[test]
fn android_arm64_classpath_filters_by_rules() {
    let v = parse_fabric(VANILLA, FABRIC).unwrap();
    let cp = classpath(&v, &ctx(Env::android("arm64")));
    assert!(cp.contains("natives-linux-arm64"));
    assert!(!cp.contains("natives-windows"));
    assert!(cp.ends_with("versions/1.21.11/1.21.11.jar"));
    assert!(cp.split(':').next().unwrap().ends_with("fabric-loader-0.17.2.jar"));
    // different arch drops the arm64 natives
    let cp_x86 = classpath(&v, &ctx(Env::android("x86")));
    assert!(!cp_x86.contains("natives-linux-arm64"));
}

#[test]
fn launch_args_are_fully_substituted() {
    let v = parse_fabric(VANILLA, FABRIC).unwrap();
    let args = build_args(&v, &ctx(Env::android("arm64")));
    assert!(args.iter().all(|a| !a.contains("${")), "unresolved placeholder in {:?}", args);
    let pos = args.iter().position(|a| a == "net.fabricmc.loader.impl.launch.knot.KnotClient").unwrap();
    assert!(args[..pos].contains(&"-cp".to_string()));
    let after = &args[pos + 1..];
    let i = after.iter().position(|a| a == "--username").unwrap();
    assert_eq!(after[i + 1], "Tester");
    assert!(after.contains(&"/data/bodever/assets".to_string()));
    // feature-gated args are off by default
    assert!(!after.contains(&"--demo".to_string()));
    assert!(!after.contains(&"--width".to_string()));
    // windows/osx-only jvm args are dropped
    assert!(!args.iter().any(|a| a.contains("HeapDumpPath") || a == "-XstartOnFirstThread"));
}

#[test]
fn resolution_feature_turns_on_width_height() {
    let v = parse_fabric(VANILLA, FABRIC).unwrap();
    let mut env = Env::android("arm64");
    env.features.push("has_custom_resolution".into());
    let args = build_args(&v, &ctx(env));
    let i = args.iter().position(|a| a == "--width").unwrap();
    assert_eq!(args[i + 1], "854");
}

#[test]
fn download_plan_respects_rules() {
    let v = parse_fabric(VANILLA, FABRIC).unwrap();
    let plan = install::plan_downloads(&v, &ctx(Env::android("arm64")));
    assert!(plan.iter().any(|d| d.url.ends_with("client.jar")));
    assert!(plan.iter().all(|d| !d.url.contains("natives-windows")));
}

#[test]
fn asset_plan_uses_hash_layout() {
    let idx = Json::parse(r#"{"objects":{"icons/a.png":{"hash":"abcdef0123456789abcdef0123456789abcdef01","size":5}}}"#).unwrap();
    let p = install::plan_assets(&idx, &ctx(Env::android("arm64"))).unwrap();
    assert_eq!(p[0].url, "https://resources.download.minecraft.net/ab/abcdef0123456789abcdef0123456789abcdef01");
    assert!(p[0].dest.ends_with("objects/ab/abcdef0123456789abcdef0123456789abcdef01"));
}

struct Mock(Vec<u8>);
impl Http for Mock {
    fn get(&self, _: &str) -> Result<Vec<u8>, String> {
        Ok(self.0.clone())
    }
}

#[test]
fn ensure_verifies_sha1_and_caches() {
    let dir = std::env::temp_dir().join(format!("bodever-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let good = Download {
        url: "https://example.invalid/x".into(),
        dest: dir.join("a/b/x.jar"),
        sha1: Some("a9993e364706816aba3e25717850c26c9cd0d89d".into()), // sha1("abc")
    };
    assert_eq!(install::ensure(&Mock(b"abc".to_vec()), &good), Ok(true));
    assert_eq!(std::fs::read(&good.dest).unwrap(), b"abc");
    // second call: cached, no download even if the server would now return garbage
    assert_eq!(install::ensure(&Mock(b"zzz".to_vec()), &good), Ok(false));
    // corrupted download is rejected and nothing is written
    let bad = Download { dest: dir.join("bad.jar"), ..good.clone() };
    assert!(install::ensure(&Mock(b"abd".to_vec()), &bad).unwrap_err().contains("sha1 mismatch"));
    assert!(!bad.dest.exists());
    // corrupted cached file gets replaced
    std::fs::write(&good.dest, b"corrupt").unwrap();
    assert_eq!(install::ensure(&Mock(b"abc".to_vec()), &good), Ok(true));
    let _ = std::fs::remove_dir_all(&dir);
}
