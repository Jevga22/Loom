fn main() {
    println!("cargo:rerun-if-changed=src");
    if std::env::var("CARGO_CFG_TARGET_OS").is_ok_and(|os| os == "linux") {
        println!("cargo:rustc-link-lib=m");
    }
    if std::env::var("CARGO_CFG_TARGET_ENV").is_ok_and(|env| env == "msvc") {
        let manifest = std::path::absolute("../desktop/windows/LoomDesktop.exe.manifest").expect("the manifest has a path");
        println!("cargo:rerun-if-changed={}", manifest.display());
        for argument in ["/STACK:8388608", "/MANIFEST:EMBED", "/MANIFESTUAC:NO", &format!("/MANIFESTINPUT:{}", manifest.display())] {
            println!("cargo:rustc-link-arg-bin=LoomDesktop={argument}");
        }
    }
}
