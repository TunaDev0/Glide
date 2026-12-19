fn main() {
    println!("cargo:rerun-if-changed=native/native.mm");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        cc::Build::new()
            .file("native/native.mm")
            .cpp(true)
            .flag("-std=c++17")
            .flag("-fobjc-arc")
            .flag("-Wno-deprecated-declarations")
            .compile("glide_native");
        for framework in ["ApplicationServices", "CoreGraphics", "AppKit", "Foundation"] {
            println!("cargo:rustc-link-lib=framework={framework}");
        }
    }
}
