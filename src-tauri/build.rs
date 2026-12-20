fn main() {
    #[cfg(target_os = "macos")]
    {
        println!("cargo:rerun-if-changed=src/pdf/apple.m");
        cc::Build::new()
            .file("src/pdf/apple.m")
            .flag("-fobjc-arc")
            .flag("-fobjc-exceptions")
            .compile("toolbox_pdf");
        for name in ["Foundation", "CoreGraphics"] {
            println!("cargo:rustc-link-lib=framework={name}");
        }
    }
    tauri_build::build()
}
