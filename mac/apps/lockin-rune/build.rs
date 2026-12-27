//! Gives the Windows program its icon and version (drawn by Explorer and the taskbar).
fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico"); println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") { return; }
    let (out, v) = (std::env::var("OUT_DIR").unwrap(), std::env::var("CARGO_PKG_VERSION").unwrap());
    let n = v.replace('.', ",");
    let ico = std::path::Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("assets/icon.ico").to_string_lossy().replace('\\', "/");
    let rc = format!(r#"1 ICON "{ico}"
1 VERSIONINFO
FILEVERSION {n},0
PRODUCTVERSION {n},0
BEGIN
 BLOCK "StringFileInfo" BEGIN BLOCK "040904b0" BEGIN
  VALUE "FileDescription", "Lockin"
  VALUE "ProductName", "Lockin"
  VALUE "FileVersion", "{v}"
  VALUE "ProductVersion", "{v}"
 END END
 BLOCK "VarFileInfo" BEGIN VALUE "Translation", 0x409, 1200 END
END
"#);
    std::fs::write(format!("{out}/app.rc"), rc).unwrap();
    // windres makes an object for the GNU linker; with Microsoft's tools, rc.exe makes a .res
    let gnu = std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("gnu");
    let made = if gnu { ["x86_64-w64-mingw32-windres", "windres"].iter().any(|w| std::process::Command::new(w).args([&format!("{out}/app.rc"), "-O", "coff", "-o", &format!("{out}/app.o")]).status().is_ok_and(|s| s.success())).then(|| format!("{out}/app.o")) }
        else { std::process::Command::new("rc").args(["/nologo", "/fo", &format!("{out}/app.res"), &format!("{out}/app.rc")]).status().is_ok_and(|s| s.success()).then(|| format!("{out}/app.res")) };
    match made { Some(f) => println!("cargo:rustc-link-arg-bins={f}"), None => println!("cargo:warning=no resource compiler: the program will have no icon") }
}
