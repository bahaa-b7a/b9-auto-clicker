fn main() {
    println!("cargo:rerun-if-changed=assets/b9.rc");
    println!("cargo:rerun-if-changed=assets/b9.manifest");
    println!("cargo:rerun-if-changed=assets/icon.ico");
    embed_resource::compile("assets/b9.rc", embed_resource::NONE)
        .manifest_required()
        .expect("embedding the icon and manifest failed");
}
