fn main() {
    load_dlls_from_system32_only();
    tauri_build::build()
}

/// Windows looks for the DLLs of an executable next to it first: in the folder of downloads, any
/// file could take the place of a system DLL.
fn load_dlls_from_system32_only() {
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        println!("cargo:rustc-link-arg-bins=/DEPENDENTLOADFLAG:0x800");
    }
}
