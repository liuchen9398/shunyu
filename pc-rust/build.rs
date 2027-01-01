//! 构建脚本：从 `VERSION` 读取版本号，注入程序常量 `SHUNYU_VERSION`，并写入 Windows 可执行文件版本资源。

use std::path::PathBuf;

fn main() {
    println!("cargo:rerun-if-changed=VERSION");
    println!("cargo:rerun-if-changed=assets/shunyu.ico");
    let icon = std::env::current_dir()
        .map(|d| d.join("assets").join("shunyu.ico"))
        .unwrap_or_else(|_| PathBuf::from("assets/shunyu.ico"))
        .to_string_lossy()
        .replace('\\', "/");
    let version = std::fs::read_to_string("VERSION")
        .expect("pc-rust/VERSION not found")
        .trim()
        .to_string();
    let numeric = version.split('-').next().unwrap_or(&version);
    let parts: Vec<&str> = numeric.split('.').collect();
    if parts.len() != 3 || parts.iter().any(|p| p.is_empty() || p.parse::<u32>().is_err()) {
        panic!("VERSION must look like MAJOR.MINOR.PATCH[-suffix], got {version:?}");
    }
    let csv = format!("{}, {}, {}, 0", parts[0], parts[1], parts[2]);
    println!("cargo:rustc-env=SHUNYU_VERSION={version}");

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let rc = format!(
        r#"#include <winver.h>
1 ICON "{icon}"

VS_VERSION_INFO VERSIONINFO
 FILEVERSION {csv}
 PRODUCTVERSION {csv}
 FILEFLAGSMASK 0x3fL
 FILEFLAGS 0x0L
 FILEOS 0x40004L
 FILETYPE 0x1L
 FILESUBTYPE 0x0L
BEGIN
    BLOCK "StringFileInfo"
    BEGIN
        BLOCK "040904b0"
        BEGIN
            VALUE "CompanyName", "Shunyu"
            VALUE "FileDescription", "Shunyu"
            VALUE "FileVersion", "{version}"
            VALUE "InternalName", "Shunyu"
            VALUE "OriginalFilename", "Shunyu.exe"
            VALUE "ProductName", "Shunyu"
            VALUE "ProductVersion", "{version}"
        END
    END
    BLOCK "VarFileInfo"
    BEGIN
        VALUE "Translation", 0x409, 1200
    END
END
"#
    );
    let rc_path = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("winres.rc");
    std::fs::write(&rc_path, rc).expect("write winres.rc");
    embed_resource::compile(&rc_path, embed_resource::NONE)
        .manifest_optional()
        .expect("compile Windows version resource");
}
