//! Embeds the icon, version info and application manifest (comctl32 v6, PerMonitorV2 DPI,
//! long paths, UTF-8) into rivet.exe.

use std::path::PathBuf;

fn main() {
    println!("cargo:rerun-if-changed=res/rivet.ico");
    println!("cargo:rerun-if-changed=res/rivet.manifest");
    println!("cargo:rerun-if-changed=build.rs");
    let dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("res");
    let ver = std::env::var("CARGO_PKG_VERSION").unwrap();
    let mut parts: Vec<u32> = ver.split(|c| c == '.' || c == '-').filter_map(|p| p.parse().ok()).collect();
    parts.resize(4, 0);
    let comma = parts.iter().map(|p| p.to_string()).collect::<Vec<_>>().join(",");
    let esc = |p: PathBuf| p.to_string_lossy().replace('\\', "/");
    let rc = format!(
        r#"#include <winver.h>
1 ICON "{ico}"
1 24 "{manifest}"
VS_VERSION_INFO VERSIONINFO
FILEVERSION {comma}
PRODUCTVERSION {comma}
FILEFLAGSMASK 0x3fL
FILEFLAGS 0x0L
FILEOS VOS_NT_WINDOWS32
FILETYPE VFT_APP
FILESUBTYPE 0x0L
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904b0"
    BEGIN
      VALUE "CompanyName", "Rivet"
      VALUE "FileDescription", "Rivet file manager"
      VALUE "FileVersion", "{ver}"
      VALUE "InternalName", "rivet"
      VALUE "OriginalFilename", "rivet.exe"
      VALUE "ProductName", "Rivet"
      VALUE "ProductVersion", "{ver}"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x409, 1200
  END
END
"#,
        ico = esc(dir.join("rivet.ico")),
        manifest = esc(dir.join("rivet.manifest")),
    );
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("rivet.rc");
    std::fs::write(&out, rc).unwrap();
    embed_resource::compile(&out, embed_resource::NONE).manifest_required().unwrap();
}
