fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("linux")
        || std::env::var("PROFILE").as_deref() != Ok("release")
    {
        return;
    }

    for flag in [
        "-Wl,--gc-sections",
        "-Wl,--icf=all",
        "-Wl,-z,pack-relative-relocs",
    ] {
        println!("cargo:rustc-link-arg-bin=qelvo={flag}");
    }
}
