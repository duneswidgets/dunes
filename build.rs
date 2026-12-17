fn main() {
    println!("cargo:rerun-if-changed=assets/dunes.ico");
    println!("cargo:rerun-if-changed=assets/dunes.rc");
    println!("cargo:rerun-if-changed=assets/dunes.manifest");
    println!("cargo:rustc-link-arg-bin=dunes=/MANIFEST:NO");
    embed_resource::compile("assets/dunes.rc", embed_resource::NONE)
        .manifest_required()
        .expect("Windows resource compiler required");
}
