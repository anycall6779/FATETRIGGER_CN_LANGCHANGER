use std::{env, fs, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=app.manifest");
    println!("cargo:rustc-link-arg-bin=FateLanguageTool=/MANIFEST:EMBED");
    println!("cargo:rustc-link-arg-bin=FateLanguageTool=/MANIFESTINPUT:app.manifest");
    println!("cargo:rerun-if-env-changed=FLS_ICON");
    println!("cargo:rerun-if-env-changed=RC");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let icon = if let Some(source) = env::var_os("FLS_ICON") {
        println!("cargo:rerun-if-changed={}", source.to_string_lossy());
        fs::copy(source, out.join("local.ico")).expect("copy local icon");
        "101 ICON \"local.ico\""
    } else {
        ""
    };
    let v = env!("CARGO_PKG_VERSION");
    let numbers = v.replace('.', ",");
    println!("cargo:rerun-if-changed=src/history.rc");
    let history = include_str!("src/history.rc");
    let rc = format!(
        r#"#pragma code_page(65001)
{icon}
{history}
1 VERSIONINFO
FILEVERSION {numbers},0
PRODUCTVERSION {numbers},0
FILEOS 0x40004
FILETYPE 1
BEGIN
 BLOCK "StringFileInfo"
 BEGIN
  BLOCK "041204B0"
  BEGIN
   VALUE "CompanyName", "corsair\0"
   VALUE "ProductName", "FateLanguageSwitch\0"
   VALUE "FileDescription", "FateLanguageSwitch — 페이트 트리거 언어 설정\0"
   VALUE "InternalName", "FateLanguageSwitch\0"
   VALUE "OriginalFilename", "FateLanguageSwitch.exe\0"
   VALUE "ProductVersion", "{v}\0"
   VALUE "FileVersion", "{v}\0"
  END
 END
 BLOCK "VarFileInfo"
 BEGIN
  VALUE "Translation", 0x0412, 1200
 END
END
"#
    );
    fs::write(out.join("app.rc"), rc).unwrap();
    let compiler = env::var_os("RC").map(PathBuf::from).or_else(|| {
        let sdk = PathBuf::from(env::var_os("ProgramFiles(x86)")?).join("Windows Kits/10/bin");
        fs::read_dir(sdk).ok()?.flatten()
            .map(|entry| entry.path().join("x64/rc.exe"))
            .filter(|path| path.is_file()).max()
    }).unwrap_or_else(|| PathBuf::from("rc.exe"));
    let status = Command::new(compiler)
        .current_dir(&out)
        .args(["/nologo", "/fo", "app.res", "app.rc"])
        .status()
        .expect("Set RC to the Windows SDK rc.exe path");
    assert!(status.success(), "resource compilation failed");
    println!(
        "cargo:rustc-link-arg-bin=FateLanguageTool={}",
        out.join("app.res").display()
    );
}
