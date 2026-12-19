fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut build = cc::Build::new();
        build
            .cpp(true)
            .std("c++17")
            .file("native/native.cpp")
            .flag_if_supported("/EHsc")
            .flag_if_supported("/W3")
            .compile("glide-win-native");
        println!("cargo:rustc-link-lib=user32");
        println!("cargo:rustc-link-lib=gdi32");
        println!("cargo:rustc-link-lib=shell32");
        println!("cargo:rerun-if-changed=native/native.cpp");
        println!("cargo:rerun-if-changed=native/keymap.h");
    }
}
