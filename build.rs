fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        println!("cargo:rerun-if-changed=assets/skar.rc");
        println!("cargo:rerun-if-changed=assets/icons/skar.ico");
        embed_resource::compile("assets/skar.rc", embed_resource::NONE)
            .manifest_required()
            .expect("compile the Skar executable icon");
    }
}
