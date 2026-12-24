use std::path::Path;

/// Files of `scripts/fetch-stt-runtime.mjs` (dictation), bundled by `tauri.conf.json`.
const STT: [&str; 6] = [
    "sherpa-onnx-c-api.dll",
    "onnxruntime.dll",
    "silero_vad.onnx",
    "directml/onnxruntime.dll",
    "directml/DirectML.dll",
    "licenses/DirectML-LICENSE.txt",
];

fn main() {
    let dir = Path::new("resources/stt");
    println!("cargo:rerun-if-changed=resources/stt");
    // tauri-build refuses a config whose resources do not exist. `tauri dev` / `tauri build`
    // fetch them first; a plain `cargo check` / `cargo test` (CI) must work without them.
    if STT.iter().any(|f| !dir.join(f).is_file()) && std::env::var_os("TAURI_CONFIG").is_none() {
        println!("cargo:warning=dictation runtime is not fetched (node scripts/fetch-stt-runtime.mjs)");
        std::env::set_var("TAURI_CONFIG", r#"{"bundle":{"resources":null}}"#);
    }
    // sherpa-onnx loads on first use, in the recognition process: the app starts without it,
    // and starts even when an antivirus took the file away.
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        println!("cargo:rustc-link-arg-bins=/DELAYLOAD:sherpa-onnx-c-api.dll");
        println!("cargo:rustc-link-arg-bins=delayimp.lib");
        // "Nothing imported": the empty test harness of `main.rs`.
        println!("cargo:rustc-link-arg-bins=/IGNORE:4199");
    }
    tauri_build::build()
}
