# bodever

Rust core for a Minecraft: Java Edition launcher aimed at Android (target: 1.21.11 + Fabric).

## Status (v0.1)
Working and tested on desktop (`cargo test`):
- dependency-free JSON, SHA-1, MD5
- Mojang version JSON + Fabric profile parsing, OS/arch/feature rule evaluation, Fabric merge
- classpath + JVM/game argument building (offline accounts)
- download planning for client/libraries/assets with SHA-1 verification and atomic writes

NOT done yet (see ROADMAP): actually running the game on Android (Android JRE 21, GL renderer, LWJGL/GLFW shim),
JNI + Android UI, Fabric/Mojang metadata fetching with a real HTTP client, Microsoft login.

## Layout
- `crates/core` platform-independent logic (no UI/Android code)
- `crates/cli`  dev CLI: `bodever uuid|plan|install`

## Try
    cargo test
    cargo run -- plan --version crates/core/tests/fixtures/vanilla.json \
        --fabric crates/core/tests/fixtures/fabric.json --user Tester --root /data/bodever

The JSON files in `tests/fixtures` are hand-written samples of the real format, not copies of Mojang's files.

## ROADMAP
1. Replace `CurlHttp` with a real client (ureq/reqwest) + fetch `version_manifest_v2` and Fabric `profile/json`.
2. Install pipeline: natives extraction, parallel downloads, resume.
3. Android: `cargo-ndk` build of core as `.so`, JNI bridge, thin UI.
4. Runtime layer: reuse Pojav/Zalith-style Android JRE + renderer (check licenses: GPL/LGPL).
5. Mods: Fabric API + WaterFrames needs a working video/ffmpeg path on Android - test early.
