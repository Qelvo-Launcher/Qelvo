fn main() {
    println!("cargo:rerun-if-changed=linker/discard-eh-frame.ld");

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("linux")
        || std::env::var("PROFILE").as_deref() != Ok("release")
    {
        return;
    }

    let manifest_dir =
        std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR must be set by Cargo");
    let script = format!("{manifest_dir}/linker/discard-eh-frame.ld");

    for flag in [
        "-Wl,--gc-sections".to_owned(),
        "-Wl,--icf=all".to_owned(),
        "-Wl,-z,pack-relative-relocs".to_owned(),
        "-Wl,--no-eh-frame-hdr".to_owned(),
        format!("-Wl,--script={script}"),
    ] {
        println!("cargo:rustc-link-arg-bin=qelvo={flag}");
    }
}
