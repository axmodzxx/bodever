use bodever_core::auth::{offline_uuid, OfflineAccount};
use bodever_core::install::{self, CurlHttp, Download, Http};
use bodever_core::installer::install_version;
use bodever_core::json::Json;
use bodever_core::launch::{build_args, LaunchCtx};
use bodever_core::version::Env;
use bodever_core::{parse_fabric, parse_version};
use std::path::PathBuf;

const HELP: &str = "\
bodever - Minecraft Java launcher core (dev CLI)

USAGE:
  bodever uuid <name>
      Print the offline-mode UUID for a player name.

  bodever plan --version <vanilla.json> [--fabric <fabric-profile.json>] [--root <dir>]
               [--user <name>] [--arch <arm64|x86|...>] [--java <path>]
      Print the java command line that would be used (no network needed).

  bodever selftest
      Run built-in checks against embedded sample data (used by the Android test app).

  bodever bench
      Measure SHA-1 throughput, JSON parsing and launch-command building speed.

  bodever launch <mc-version> [--fabric] [--root <dir>] [--user <name>] [--java <path>]
                 [--ram <MB>]
      Install (if needed) and start the game. On Windows x64 the right Java is downloaded
      automatically unless --java is given.

  bodever install-version <mc-version> [--fabric] [--root <dir>] [--user <name>]
                          [--arch <arch>] [--java <path>] [--threads <n>]
      Download Minecraft (and the newest stable Fabric loader with --fabric) over HTTPS,
      verify every file, then print the launch command.

  bodever install --version <vanilla.json> [--fabric <fabric-profile.json>] [--root <dir>]
                  [--user <name>] [--arch <arch>]
      Download client jar, libraries and assets (verified by SHA-1). Dev build uses curl.
";

struct Opts {
    version: Option<String>,
    fabric: Option<String>,
    root: PathBuf,
    user: String,
    arch: String,
    java: String,
}

fn parse_opts(args: &[String]) -> Result<Opts, String> {
    let mut o = Opts {
        version: None,
        fabric: None,
        root: PathBuf::from("./bodever-data"),
        user: "Player".into(),
        arch: String::new(),
        java: "java".into(),
    };
    let mut it = args.iter();
    while let Some(flag) = it.next() {
        let mut val = || it.next().cloned().ok_or(format!("missing value for {flag}"));
        match flag.as_str() {
            "--version" => o.version = Some(val()?),
            "--fabric" => o.fabric = Some(val()?),
            "--root" => o.root = PathBuf::from(val()?),
            "--user" => o.user = val()?,
            "--arch" => o.arch = val()?,
            "--java" => o.java = val()?,
            other => return Err(format!("unknown option {other}")),
        }
    }
    Ok(o)
}

fn read(path: &str) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))
}

fn load(o: &Opts) -> Result<(bodever_core::version::Version, LaunchCtx), String> {
    let vanilla = read(o.version.as_deref().ok_or("--version is required")?)?;
    let v = match &o.fabric {
        Some(f) => parse_fabric(&vanilla, &read(f)?)?,
        None => parse_version(&vanilla)?,
    };
    let acc = OfflineAccount::new(&o.user)?;
    let ctx = LaunchCtx::offline(&o.root, &v.id, &v.jar_id, &acc.username, &acc.uuid, env_for(&o.arch));
    Ok((v, ctx))
}

fn run(args: Vec<String>) -> Result<(), String> {
    match args.first().map(String::as_str) {
        Some("uuid") => {
            println!("{}", offline_uuid(args.get(1).ok_or("usage: bodever uuid <name>")?));
            Ok(())
        }
        Some("plan") => {
            let o = parse_opts(&args[1..])?;
            let (v, ctx) = load(&o)?;
            if let Some(j) = v.java_major {
                eprintln!("# requires Java {j}+");
            }
            let mut cmd = vec![o.java.clone()];
            cmd.extend(build_args(&v, &ctx));
            println!("{}", cmd.iter().map(|a| shell_quote(a)).collect::<Vec<_>>().join(" "));
            Ok(())
        }
        Some("launch") => launch_cmd(&args[1..]),
        Some("install-version") => install_version_cmd(&args[1..]),
        Some("selftest") => selftest(),
        Some("bench") => {
            bench();
            Ok(())
        }
        Some("install") => {
            let o = parse_opts(&args[1..])?;
            let (v, ctx) = load(&o)?;
            let http = make_http();
            let mut jobs: Vec<Download> = install::plan_downloads(&v, &ctx);
            if let Some(idx) = install::asset_index_download(&v, &ctx) {
                install::ensure(&*http, &idx)?;
                let index = Json::parse(&read(&idx.dest.to_string_lossy())?)?;
                jobs.extend(install::plan_assets(&index, &ctx)?);
            }
            let total = jobs.len();
            let mut fetched = 0;
            for (i, d) in jobs.iter().enumerate() {
                if install::ensure(&*http, d)? {
                    fetched += 1;
                }
                if (i + 1) % 200 == 0 || i + 1 == total {
                    eprintln!("[{}/{}] {} downloaded", i + 1, total, fetched);
                }
            }
            println!("done: {total} files checked, {fetched} downloaded");
            Ok(())
        }
        _ => {
            print!("{HELP}");
            Ok(())
        }
    }
}

#[cfg(feature = "net")]
fn make_http() -> Box<dyn Http + Sync> {
    Box::new(bodever_net::UreqHttp::new())
}

#[cfg(not(feature = "net"))]
fn make_http() -> Box<dyn Http + Sync> {
    Box::new(CurlHttp)
}

/// Host environment; `--arch` only overrides the architecture string (used by the Android build).
fn env_for(arch: &str) -> Env {
    let mut e = Env::host();
    if !arch.is_empty() {
        e.arch = arch.to_string();
    }
    e
}

#[cfg(feature = "net")]
fn find_java(root: &std::path::Path, major: u32, say: &(dyn Fn(&str) + Sync)) -> String {
    match bodever_net::jre::ensure_java(&bodever_net::UreqHttp::new(), root, major, say) {
        Ok(p) => p.to_string_lossy().into_owned(),
        Err(e) => {
            say(&format!("Could not set up Java {major} automatically ({e}); using `java` from PATH."));
            "java".to_string()
        }
    }
}

#[cfg(not(feature = "net"))]
fn find_java(_root: &std::path::Path, major: u32, say: &(dyn Fn(&str) + Sync)) -> String {
    say(&format!("Automatic Java download is not built in; using `java` from PATH (needs Java {major}+)."));
    "java".to_string()
}

fn launch_cmd(args: &[String]) -> Result<(), String> {
    let mc = args.first().filter(|a| !a.starts_with("--")).ok_or("usage: bodever launch <mc-version> [--fabric] ...")?;
    let (mut fabric, mut root, mut user, mut java, mut ram) =
        (false, PathBuf::from("./bodever-data"), "Player".to_string(), None::<String>, 3072u32);
    let mut it = args[1..].iter();
    while let Some(flag) = it.next() {
        let mut val = || it.next().cloned().ok_or(format!("missing value for {flag}"));
        match flag.as_str() {
            "--fabric" => fabric = true,
            "--root" => root = PathBuf::from(val()?),
            "--user" => user = val()?,
            "--java" => java = Some(val()?),
            "--ram" => ram = val()?.parse().map_err(|_| "--ram needs a number of MB")?,
            other => return Err(format!("unknown option {other}")),
        }
    }
    let http = make_http();
    let say = |m: &str| {
        println!("{m}");
        use std::io::Write;
        let _ = std::io::stdout().flush();
    };
    let r = install_version(&*http, &root, mc, fabric, Env::host(), &user, 8, &say)?;
    let java = match java {
        Some(j) => j,
        None => find_java(&root, r.version.java_major.unwrap_or(21), &say),
    };
    std::fs::create_dir_all(&r.ctx.game_dir).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&r.ctx.natives_dir).map_err(|e| e.to_string())?;
    let mut jvm = vec![format!("-Xmx{ram}M"), format!("-Xms{}M", ram.min(1024))];
    jvm.extend(build_args(&r.version, &r.ctx));
    say(&format!("Starting {} as {user} ...", r.version.id));
    let status = std::process::Command::new(&java)
        .args(&jvm)
        .current_dir(&r.ctx.game_dir)
        .status()
        .map_err(|e| format!("cannot start `{java}`: {e}"))?;
    say(&format!("Game exited with {status}"));
    if status.success() { Ok(()) } else { Err(format!("game exited with {status}")) }
}

fn install_version_cmd(args: &[String]) -> Result<(), String> {
    let mc = args.first().filter(|a| !a.starts_with("--")).ok_or("usage: bodever install-version <mc-version> [--fabric] ...")?;
    let (mut fabric, mut root, mut user, mut arch, mut java, mut threads) =
        (false, PathBuf::from("./bodever-data"), "Player".to_string(), String::new(), "java".to_string(), 8usize);
    let mut it = args[1..].iter();
    while let Some(flag) = it.next() {
        let mut val = || it.next().cloned().ok_or(format!("missing value for {flag}"));
        match flag.as_str() {
            "--fabric" => fabric = true,
            "--root" => root = PathBuf::from(val()?),
            "--user" => user = val()?,
            "--arch" => arch = val()?,
            "--java" => java = val()?,
            "--threads" => threads = val()?.parse().map_err(|_| "--threads needs a number")?,
            other => return Err(format!("unknown option {other}")),
        }
    }
    let http = make_http();
    let started = std::time::Instant::now();
    let say = |m: &str| {
        println!("{m}");
        use std::io::Write;
        let _ = std::io::stdout().flush();
    };
    let r = install_version(&*http, &root, mc, fabric, env_for(&arch), &user, threads, &say)?;
    println!("\nInstalled {} in {:.1}s: {} files ({} downloaded)", r.version.id, started.elapsed().as_secs_f64(), r.files_total, r.files_downloaded);
    if let Some(j) = r.version.java_major {
        println!("Requires Java {j}+");
    }
    let mut cmd = vec![java];
    cmd.extend(build_args(&r.version, &r.ctx));
    println!("\nLaunch command:\n{}", cmd.iter().map(|a| shell_quote(a)).collect::<Vec<_>>().join(" "));
    Ok(())
}

const SAMPLE_VANILLA: &str = include_str!("../../core/tests/fixtures/vanilla.json");
const SAMPLE_FABRIC: &str = include_str!("../../core/tests/fixtures/fabric.json");

fn selftest() -> Result<(), String> {
    use bodever_core::hash::{md5, sha1_hex, to_hex};
    use bodever_core::launch::classpath;
    use std::path::Path;
    println!("bodever {} | {} {}", env!("CARGO_PKG_VERSION"), std::env::consts::OS, std::env::consts::ARCH);
    let mut fails = 0;
    let mut check = |name: &str, ok: bool| {
        println!("[{}] {}", if ok { "PASS" } else { "FAIL" }, name);
        if !ok {
            fails += 1;
        }
    };
    check("sha1(abc)", sha1_hex(b"abc") == "a9993e364706816aba3e25717850c26c9cd0d89d");
    check("md5(abc)", to_hex(&md5(b"abc")) == "900150983cd24fb0d6963f7d28e17f72");
    let v = parse_fabric(SAMPLE_VANILLA, SAMPLE_FABRIC)?;
    check("fabric main class", v.main_class.ends_with("KnotClient"));
    check("fabric asm overrides vanilla", v.libraries.iter().filter(|l| l.name.contains(":asm:")).count() == 1);
    let acc = OfflineAccount::new("Tester")?;
    let ctx = LaunchCtx::offline(Path::new("/data/bodever"), &v.id, &v.jar_id, &acc.username, &acc.uuid, Env::android("arm64"));
    let cp = classpath(&v, &ctx);
    check("arm64 natives in classpath", cp.contains("natives-linux-arm64"));
    check("windows natives excluded", !cp.contains("natives-windows"));
    check("client jar from vanilla folder", cp.ends_with("versions/1.21.11/1.21.11.jar"));
    let args = build_args(&v, &ctx);
    check("no unresolved placeholders", args.iter().all(|a| !a.contains("${")));
    check("offline uuid is v3", acc.uuid.as_bytes()[14] == b'3');
    if fails == 0 {
        println!("\nALL CHECKS PASSED");
        Ok(())
    } else {
        Err(format!("{fails} check(s) failed"))
    }
}

fn bench() {
    use bodever_core::hash::sha1;
    use std::time::Instant;
    println!("bodever bench | {} {} | {} logical CPUs", std::env::consts::OS, std::env::consts::ARCH,
        std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1));

    let data = vec![0xA5u8; 8 * 1024 * 1024];
    let t = Instant::now();
    let mut sink = 0u8;
    for _ in 0..4 {
        sink ^= sha1(&data)[0];
    }
    let secs = t.elapsed().as_secs_f64();
    println!("sha1 verify : {:.1} MB/s (32 MB in {:.2}s) [{}]", 32.0 / secs, secs, sink);

    let n = 2000;
    let t = Instant::now();
    for _ in 0..n {
        std::hint::black_box(parse_fabric(SAMPLE_VANILLA, SAMPLE_FABRIC).unwrap());
    }
    println!("parse+merge : {:.1} us/iter ({n} iters)", t.elapsed().as_secs_f64() * 1e6 / n as f64);

    let v = parse_fabric(SAMPLE_VANILLA, SAMPLE_FABRIC).unwrap();
    let ctx = LaunchCtx::offline(std::path::Path::new("/data/bodever"), &v.id, &v.jar_id, "Tester", "u", Env::android("arm64"));
    let n = 5000;
    let t = Instant::now();
    for _ in 0..n {
        std::hint::black_box(build_args(&v, &ctx));
    }
    println!("build args  : {:.1} us/iter ({n} iters)", t.elapsed().as_secs_f64() * 1e6 / n as f64);
    println!("\nnote: these measure launcher logic only, not Minecraft FPS.");
}

fn shell_quote(s: &str) -> String {
    if !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || "-_./:=,@+".contains(c)) {
        s.to_string()
    } else {
        format!("'{}'", s.replace('\'', "'\\''"))
    }
}

fn main() {
    if let Err(e) = run(std::env::args().skip(1).collect()) {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
}
