use std::path::PathBuf;

fn main() {
    println!("cargo:rerun-if-env-changed=RADAR_SEAL_LIB_DIR");
    println!("cargo:rustc-check-cfg=cfg(radar_seal_stub)");
    let target = std::env::var("TARGET").unwrap();
    let dir = std::env::var_os("RADAR_SEAL_LIB_DIR").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").unwrap()).join("lib").join(&target));
    let lib = dir.join("radar_seal.lib");
    if !lib.exists() {
        // The seal is a Windows x64 library: other targets get a stub that cannot seal or check stakes, so the
        // upload stays off there. A Windows build without it is still a mistake.
        if target.ends_with("-windows-msvc") {
            panic!("{} is missing: only x86_64-pc-windows-msvc has the upload seal (tools/build-model-lib.ps1 -Crate radar-seal)", lib.display());
        }
        println!("cargo:rustc-cfg=radar_seal_stub");
        println!("cargo:warning={} is missing: building without the upload seal (uploads stay off)", lib.display());
        return;
    }
    println!("cargo:rerun-if-changed={}", lib.display());
    println!("cargo:rustc-link-search=native={}", dir.display());
    println!("cargo:rustc-link-lib=static=radar_seal");
}
