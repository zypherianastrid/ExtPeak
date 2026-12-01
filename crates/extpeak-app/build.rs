//! Resource Windows ExtPeak: ikon, version info, dan manifest.
//!
//! Resource compiler (`rc.exe`) hanya tersedia di host Windows.
//! Saat cross-check dari Linux ke target MSVC, build script memberi
//! warning dan melewati resource agar `cargo check` tetap jalan;
//! build `.exe` di Windows asli mengompilasi resource penuh.

fn main() {
    println!("cargo:rerun-if-changed=assets/extpeak.ico");
    println!("cargo:rerun-if-changed=assets/extpeak.manifest");
    let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if target_os != "windows" {
        return;
    }
    if !cfg!(windows) {
        println!(
            "cargo:warning=resource Windows ExtPeak dilewati: host bukan Windows (rc.exe tidak tersedia)"
        );
        return;
    }
    let manifest_dir = std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR");
    let icon = format!("{manifest_dir}/assets/extpeak.ico");
    let manifest = format!("{manifest_dir}/assets/extpeak.manifest");
    let version = std::env::var("CARGO_PKG_VERSION").unwrap_or_else(|_| "0.1.0".into());
    let mut parts = version.split('.').map(|p| p.parse::<u64>().unwrap_or(0));
    let major = parts.next().unwrap_or(0);
    let minor = parts.next().unwrap_or(0);
    let patch = parts.next().unwrap_or(0);
    let version_info = (major << 48) | (minor << 32) | (patch << 16);
    let mut res = winresource::WindowsResource::new();
    res.set_icon(&icon)
        .set_manifest_file(&manifest)
        .set("FileDescription", "ExtPeak — arsip dan ekstraksi")
        .set("ProductName", "ExtPeak")
        .set("InternalName", "extpeak.exe")
        .set("OriginalFilename", "extpeak.exe")
        .set("CompanyName", "ExtPeak")
        .set_version_info(winresource::VersionInfo::PRODUCTVERSION, version_info)
        .set_version_info(winresource::VersionInfo::FILEVERSION, version_info);
    if let Err(e) = res.compile() {
        panic!("gagal mengompilasi resource Windows ExtPeak: {e}");
    }
}
