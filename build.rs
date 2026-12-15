fn main() {
    println!("cargo:rustc-check-cfg=cfg(bundled_ffmpeg)");
    println!("cargo:rerun-if-env-changed=SKAR_FFMPEG_BUNDLE");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        if let Some(path) = std::env::var_os("SKAR_FFMPEG_BUNDLE") {
            let path = std::path::PathBuf::from(path);
            assert!(path.is_file(), "Missing FFmpeg bundle at {}", path.display());
            println!("cargo:rerun-if-changed={}", path.display());
            let path = path.canonicalize().expect("resolve FFmpeg bundle");
            println!("cargo:rustc-env=SKAR_FFMPEG_ZIP={}", path.display());
            println!("cargo:rustc-cfg=bundled_ffmpeg");
        }
        println!("cargo:rerun-if-changed=assets/skar.rc");
        println!("cargo:rerun-if-changed=assets/icons/skar.ico");
        embed_resource::compile("assets/skar.rc", embed_resource::NONE)
            .manifest_required()
            .expect("compile the Skar executable icon");
    }
}
