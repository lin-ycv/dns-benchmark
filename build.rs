use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/icon.ico");
    println!("cargo:rerun-if-env-changed=RC_EXE");

    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let target_env = env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    if target_os != "windows" || target_env != "msvc" {
        return;
    }

    let profile = env::var("PROFILE").unwrap_or_default();
    let rc_exe = match find_rc_exe() {
        Some(p) => p,
        None => {
            if profile == "release" {
                panic!("rc.exe not found; install Windows SDK or set RC_EXE to embed app icon.");
            }
            println!("cargo:warning=rc.exe not found; skipping Windows icon embedding in debug build.");
            return;
        }
    };

    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let icon_path = manifest_dir.join("assets").join("icon.ico");
    if !icon_path.exists() {
        if profile == "release" {
            panic!("Missing assets/icon.ico");
        }
        println!("cargo:warning=assets/icon.ico missing; skipping icon embedding.");
        return;
    }

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    let rc_path = out_dir.join("app.rc");
    let res_path = out_dir.join("app.res");

    let icon_escaped = icon_path.to_string_lossy().replace('\\', "/");
    let major = env::var("CARGO_PKG_VERSION_MAJOR").unwrap_or_else(|_| "0".into());
    let minor = env::var("CARGO_PKG_VERSION_MINOR").unwrap_or_else(|_| "1".into());
    let patch = env::var("CARGO_PKG_VERSION_PATCH").unwrap_or_else(|_| "0".into());
    let ver_str = env::var("CARGO_PKG_VERSION").unwrap_or_else(|_| "0.1.0".into());

    let rc_content = format!(
        r#"1 ICON "{icon_escaped}"

1 VERSIONINFO
FILEVERSION {major},{minor},{patch},0
PRODUCTVERSION {major},{minor},{patch},0
FILEFLAGSMASK 0x3fL
FILEFLAGS 0x0L
FILEOS 0x40004L
FILETYPE 0x1L
FILESUBTYPE 0x0L
BEGIN
    BLOCK "StringFileInfo"
    BEGIN
        BLOCK "040904B0"
        BEGIN
            VALUE "FileDescription", "DNS Benchmark\0"
            VALUE "FileVersion", "{ver_str}.0\0"
            VALUE "InternalName", "dns-benchmark\0"
            VALUE "OriginalFilename", "dns-benchmark.exe\0"
            VALUE "ProductName", "DNS Benchmark\0"
            VALUE "ProductVersion", "{ver_str}\0"
        END
    END
    BLOCK "VarFileInfo"
    BEGIN
        VALUE "Translation", 0x0409, 1200
    END
END
"#
    );

    fs::write(&rc_path, rc_content).expect("write app.rc");

    let status = Command::new(&rc_exe)
        .args(["/nologo", "/fo"])
        .arg(&res_path)
        .arg(&rc_path)
        .status()
        .expect("run rc.exe");
    if !status.success() {
        panic!("rc.exe failed with status: {}", status);
    }

    // Scope strictly to the binary so unit test executables are untouched
    println!("cargo:rustc-link-arg-bins={}", res_path.display());
}

fn find_rc_exe() -> Option<PathBuf> {
    if let Ok(explicit) = env::var("RC_EXE") {
        let p = PathBuf::from(explicit);
        if p.is_file() {
            return Some(p);
        }
    }

    if let Ok(status) = Command::new("rc.exe").arg("/?").output() {
        if status.status.success() || !status.stdout.is_empty() || !status.stderr.is_empty() {
            return Some(PathBuf::from("rc.exe"));
        }
    }

    if let Ok(sdk_bin) = env::var("WindowsSdkVerBinPath") {
        let p = Path::new(&sdk_bin).join("x64").join("rc.exe");
        if p.is_file() {
            return Some(p);
        }
    }

    // Scan Windows Kits 10 bin directory (highest version first)
    let kits = PathBuf::from(r"C:\Program Files (x86)\Windows Kits\10\bin");
    if let Ok(entries) = fs::read_dir(&kits) {
        let mut versions: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.file_name()
                    .and_then(|n| n.to_str())
                    .map(|s| s.starts_with("10."))
                    .unwrap_or(false)
            })
            .collect();
        versions.sort();
        versions.reverse();
        for dir in versions {
            let x64 = dir.join("x64").join("rc.exe");
            if x64.is_file() {
                return Some(x64);
            }
            let x86 = dir.join("x86").join("rc.exe");
            if x86.is_file() {
                return Some(x86);
            }
        }
    }

    None
}
