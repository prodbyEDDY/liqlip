use std::path::Path;

/// Files of `scripts/fetch-stt-runtime.mjs` (dictation), bundled by `tauri.conf.json`.
const STT_WINDOWS: [&str; 6] = [
    "sherpa-onnx-c-api.dll",
    "onnxruntime.dll",
    "silero_vad.onnx",
    "directml/onnxruntime.dll",
    "directml/DirectML.dll",
    "licenses/DirectML-LICENSE.txt",
];

/// The same for a Mac (`tauri.macos.conf.json`).
const STT_MACOS: [&str; 3] = ["macos/libsherpa-onnx-c-api.dylib", "macos/libonnxruntime.dylib", "silero_vad.onnx"];

fn main() {
    // `cfg(native)`: an operating system that Liqlip works on; the rest only has to compile.
    println!("cargo:rustc-check-cfg=cfg(native)");
    let os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let mac = os == "macos";
    if mac || os == "windows" {
        println!("cargo:rustc-cfg=native");
    }
    let stt: &[&str] = if mac { &STT_MACOS } else { &STT_WINDOWS };
    let dir = Path::new("resources/stt");
    println!("cargo:rerun-if-changed=resources/stt");
    // tauri-build refuses a config whose resources do not exist. `tauri dev` / `tauri build`
    // fetch them first; a plain `cargo check` / `cargo test` (CI) must work without them.
    if stt.iter().any(|f| !dir.join(f).is_file()) && std::env::var_os("TAURI_CONFIG").is_none() {
        println!("cargo:warning=dictation runtime is not fetched (node scripts/fetch-stt-runtime.mjs)");
        std::env::set_var("TAURI_CONFIG", r#"{"bundle":{"resources":null,"macOS":{"frameworks":null}}}"#);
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
