// Bind the two native components to this build and platform. A checkout
// without the worker may still build the rest of the app, but inference
// and the installed-package self check must then fail closed.
fn pin(name: &str, filename: &str) {
    use sha2::{Digest, Sha256};
    let path = format!("runtime/{filename}");
    println!("cargo:rerun-if-changed={path}");
    let data = std::fs::read(path).unwrap_or_default();
    let digest = Sha256::digest(&data);
    let hex = digest
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<Vec<_>>()
        .join("");
    println!("cargo:rustc-env={name}={hex}");
}
fn main() {
    let os = std::env::var("CARGO_CFG_TARGET_OS").unwrap();
    if os == "windows"
        && std::env::var("PROFILE").as_deref() == Ok("release")
        && std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc")
    {
        // Ask LINK to fold identical functions exposed by earlier passes.
        println!("cargo:rustc-link-arg-bin=media-toolbox=/OPT:REF,ICF=5");
    }
    pin(
        "VISION_WORKER",
        if os == "windows" {
            "toolbox-vision.exe"
        } else {
            "toolbox-vision"
        },
    );
    pin(
        "VISION_ORT",
        match os.as_str() {
            "windows" => "onnxruntime.dll",
            "macos" => "libonnxruntime.1.23.2.dylib",
            _ => "libonnxruntime.so.1.23.2",
        },
    );
    #[cfg(target_os = "macos")]
    {
        println!("cargo:rerun-if-changed=src/pdf/apple.m");
        println!("cargo:rerun-if-changed=src/desktop/window.m");
        cc::Build::new()
            .file("src/desktop/window.m")
            .file("src/pdf/apple.m")
            .flag("-fobjc-arc")
            .flag("-fobjc-exceptions")
            .compile("toolbox_pdf");
        for name in ["Foundation", "CoreGraphics", "AppKit"] {
            println!("cargo:rustc-link-lib=framework={name}");
        }
    }
    tauri_build::build()
}
