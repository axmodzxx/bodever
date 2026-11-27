use bodever_core::hash::sha1_hex;
use bodever_core::install::Http;
use bodever_core::installer::install_version;
use bodever_core::version::Env;
use std::collections::HashMap;
use std::sync::Mutex;

struct Fake {
    files: HashMap<String, Vec<u8>>,
    hits: Mutex<Vec<String>>,
}
impl Http for Fake {
    fn get(&self, url: &str) -> Result<Vec<u8>, String> {
        self.hits.lock().unwrap().push(url.to_string());
        self.files.get(url).cloned().ok_or_else(|| format!("404 {url}"))
    }
}

/// Builds a tiny fake Mojang + Fabric world with correct hashes.
fn world(corrupt_asset: bool) -> Fake {
    let mut f: HashMap<String, Vec<u8>> = HashMap::new();
    let client = b"CLIENT-JAR".to_vec();
    let lib = b"LIB-JAR".to_vec();
    let asset = b"HELLO-ASSET".to_vec();
    let asset_hash = sha1_hex(&asset);
    f.insert("https://dl/client.jar".into(), client.clone());
    f.insert("https://dl/lib.jar".into(), lib.clone());
    let served_asset = if corrupt_asset { b"TAMPERED".to_vec() } else { asset };
    f.insert(format!("https://resources.download.minecraft.net/{}/{}", &asset_hash[..2], asset_hash), served_asset);

    let index = format!(r#"{{"objects":{{"a.txt":{{"hash":"{asset_hash}","size":11}}}}}}"#);
    f.insert("https://dl/index.json".into(), index.clone().into_bytes());
    let vanilla = format!(
        r#"{{"id":"9.9","type":"release","mainClass":"net.minecraft.client.main.Main","assets":"idx",
        "assetIndex":{{"id":"idx","sha1":"{}","url":"https://dl/index.json"}},
        "downloads":{{"client":{{"sha1":"{}","url":"https://dl/client.jar"}}}},
        "arguments":{{"game":["--username","${{auth_player_name}}"],"jvm":["-cp","${{classpath}}"]}},
        "libraries":[{{"name":"a:b:1","downloads":{{"artifact":{{"path":"a/b/1/b-1.jar","sha1":"{}","url":"https://dl/lib.jar"}}}}}}]}}"#,
        sha1_hex(index.as_bytes()),
        sha1_hex(&client),
        sha1_hex(&lib)
    );
    f.insert("https://dl/9.9.json".into(), vanilla.clone().into_bytes());
    let manifest = format!(
        r#"{{"latest":{{"release":"9.9","snapshot":"9.9"}},"versions":[{{"id":"9.9","type":"release","url":"https://dl/9.9.json","sha1":"{}"}}]}}"#,
        sha1_hex(vanilla.as_bytes())
    );
    f.insert("https://piston-meta.mojang.com/mc/game/version_manifest_v2.json".into(), manifest.into_bytes());
    f.insert(
        "https://meta.fabricmc.net/v2/versions/loader/9.9".into(),
        br#"[{"loader":{"version":"1.0.0","stable":true}}]"#.to_vec(),
    );
    f.insert(
        "https://meta.fabricmc.net/v2/versions/loader/9.9/1.0.0/profile/json".into(),
        br#"{"id":"fabric-loader-1.0.0-9.9","inheritsFrom":"9.9","mainClass":"KnotClient","arguments":{"game":[],"jvm":[]},
        "libraries":[{"name":"net.fabricmc:fabric-loader:1.0.0","url":"https://maven.fabricmc.net/"}]}"#
            .to_vec(),
    );
    f.insert(
        "https://maven.fabricmc.net/net/fabricmc/fabric-loader/1.0.0/fabric-loader-1.0.0.jar".into(),
        b"FABRIC".to_vec(),
    );
    Fake { files: f, hits: Mutex::new(vec![]) }
}

fn tmp(name: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("bodever-{}-{}", name, std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

#[test]
fn installs_vanilla_plus_fabric_and_is_idempotent() {
    let root = tmp("inst");
    let http = world(false);
    let r = install_version(&http, &root, "9.9", true, Env::android("arm64"), "Tester", 4, &|_| {}).unwrap();
    assert_eq!(r.version.id, "fabric-loader-1.0.0-9.9");
    assert_eq!(r.version.main_class, "KnotClient");
    assert_eq!(std::fs::read(root.join("versions/9.9/9.9.jar")).unwrap(), b"CLIENT-JAR");
    assert_eq!(std::fs::read(root.join("libraries/a/b/1/b-1.jar")).unwrap(), b"LIB-JAR");
    assert_eq!(
        std::fs::read(root.join("libraries/net/fabricmc/fabric-loader/1.0.0/fabric-loader-1.0.0.jar")).unwrap(),
        b"FABRIC"
    );
    assert!(root.join("versions/fabric-loader-1.0.0-9.9/fabric-loader-1.0.0-9.9.json").exists());
    let asset_hash = sha1_hex(b"HELLO-ASSET");
    assert!(root.join("assets/objects").join(&asset_hash[..2]).join(&asset_hash).exists());
    assert_eq!(r.files_downloaded, 4); // client, lib, fabric-loader, asset

    // second run downloads no game files again
    let again = install_version(&http, &root, "9.9", true, Env::android("arm64"), "Tester", 4, &|_| {}).unwrap();
    assert_eq!(again.files_downloaded, 0);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn tampered_asset_fails_the_install() {
    let root = tmp("bad");
    let err = install_version(&world(true), &root, "9.9", false, Env::android("arm64"), "Tester", 2, &|_| {})
        .err()
        .expect("should fail");
    assert!(err.contains("sha1 mismatch"), "{err}");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn unknown_version_is_a_clear_error() {
    let root = tmp("unk");
    let err = install_version(&world(false), &root, "1.2.3", false, Env::android("arm64"), "Tester", 2, &|_| {})
        .err()
        .unwrap();
    assert!(err.contains("not found"), "{err}");
}
