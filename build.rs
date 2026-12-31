fn main() {
    println!("cargo:rerun-if-changed=assets/orbit.ico");
    println!("cargo:rerun-if-changed=assets/orbit.rc");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        embed_resource::compile("assets/orbit.rc", embed_resource::NONE)
            .manifest_required()
            .expect("Failed to embed the Windows application icon");
    }
}
