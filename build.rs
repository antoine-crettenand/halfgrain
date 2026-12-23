fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("macos") {
        return;
    }
    println!("cargo:rerun-if-changed=macos/Documents.m");
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("Documents.o");
    let arch = match std::env::var("CARGO_CFG_TARGET_ARCH").unwrap().as_str() {
        "aarch64" => "arm64",
        "x86_64" => "x86_64",
        other => panic!("Unsupported macOS architecture {other}"),
    };
    let status = std::process::Command::new("xcrun")
        .args([
            "clang",
            "-arch",
            arch,
            "-mmacosx-version-min=11.0",
            "-fobjc-arc",
            "-c",
            "macos/Documents.m",
            "-o",
        ])
        .arg(&out)
        .status()
        .expect("Xcode command line tools required");
    assert!(status.success(), "Cannot compile Finder document support");
    println!("cargo:rustc-link-arg-bin=halfgrain={}", out.display());
}
