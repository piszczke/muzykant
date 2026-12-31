//! Shared by the build scripts of both programs: the version, and what Windows shows about
//! the file in Properties, Task Manager and warnings.

use std::{env, io};

const MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3">
    <security><requestedPrivileges>
      <requestedExecutionLevel level="asInvoker" uiAccess="false"/>
    </requestedPrivileges></security>
  </trustInfo>
  <compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1"><application>
    <supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/>
  </application></compatibility>
  <application xmlns="urn:schemas-microsoft-com:asm.v3"><windowsSettings>
    <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness>
    <longPathAware xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">true</longPathAware>
    <activeCodePage xmlns="http://schemas.microsoft.com/SMI/2019/WindowsSettings">UTF-8</activeCodePage>
  </windowsSettings></application>
</assembly>
"#;

/// Only the release workflow makes a clean version number. Any other build says where it
/// comes from: a commit in CI, `local` elsewhere.
fn version() -> String {
    let number = env::var("CARGO_PKG_VERSION").unwrap_or_default();
    match env::var("MUZYKANT_BUILD").as_deref() {
        Ok("release") => number,
        Ok(build) if !build.is_empty() => format!("{number}+{build}"),
        _ => format!("{number}+local"),
    }
}

pub fn embed(file: &str, description: &str) -> io::Result<()> {
    let version = version();
    println!("cargo:rerun-if-env-changed=MUZYKANT_BUILD");
    println!("cargo:rerun-if-changed=../../tools/build_info.rs");
    println!("cargo:rerun-if-changed=../../assets/icon.ico");
    println!("cargo:rustc-env=MUZYKANT_VERSION={version}");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return Ok(());
    }
    if env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        // Windows looks for libraries next to the program first, and that is often the folder
        // with downloads. Everything this program links to lives in System32.
        println!("cargo:rustc-link-arg-bins=/DEPENDENTLOADFLAG:0x800");
    }
    winresource::WindowsResource::new()
        .set_language(0x0415)
        .set_icon("../../assets/icon.ico")
        .set_manifest(MANIFEST)
        .set("ProductName", "muzykant")
        .set("FileDescription", description)
        .set("CompanyName", "piszczke")
        .set("LegalCopyright", "© 2026 piszczke. Licencja MIT")
        .set("Comments", "https://github.com/piszczke/muzykant")
        .set("OriginalFilename", &format!("{file}.exe"))
        .set("InternalName", file)
        .set("ProductVersion", &version)
        .compile()
}
