//! Gives the Windows program its icon (assets/icon.ico). Other systems need nothing here:
//! macOS gets its icon from the app bundle (packaging/package-macos.sh).

use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let out = PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR"));
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    // Work inside OUT_DIR with plain file names: windres can't cope with spaces in paths.
    if std::fs::copy(manifest.join("assets").join("icon.ico"), out.join("icon.ico")).is_err() {
        println!("cargo:warning=assets/icon.ico is missing: the program gets no icon");
        return;
    }
    let version = std::env::var("CARGO_PKG_VERSION").unwrap_or_default();
    let nums: Vec<u32> = version.split('.').map(|x| x.parse().unwrap_or(0)).chain([0, 0, 0, 0]).take(4).collect();
    let rc = format!(
        "1 ICON \"icon.ico\"\n\
         1 VERSIONINFO\n\
         FILEVERSION {a},{b},{c},{d}\n\
         PRODUCTVERSION {a},{b},{c},{d}\n\
         BEGIN\n\
           BLOCK \"StringFileInfo\"\n\
           BEGIN\n\
             BLOCK \"040904B0\"\n\
             BEGIN\n\
               VALUE \"FileDescription\", \"Learning Circles\"\n\
               VALUE \"ProductName\", \"Learning Circles\"\n\
               VALUE \"FileVersion\", \"{version}\"\n\
               VALUE \"ProductVersion\", \"{version}\"\n\
               VALUE \"OriginalFilename\", \"learning-circles.exe\"\n\
             END\n\
           END\n\
           BLOCK \"VarFileInfo\"\n\
           BEGIN\n\
             VALUE \"Translation\", 0x409, 1200\n\
           END\n\
         END\n",
        a = nums[0],
        b = nums[1],
        c = nums[2],
        d = nums[3],
    );
    std::fs::write(out.join("app.rc"), rc).expect("write app.rc");
    let host_windows = cfg!(windows);
    let gnu = std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("gnu");
    if gnu {
        // MinGW (also when building for Windows on a Mac or Linux).
        let windres = if host_windows { "windres".to_string() } else { "x86_64-w64-mingw32-windres".to_string() };
        let ok = Command::new(&windres)
            .current_dir(&out)
            .args(["app.rc", "-O", "coff", "-o", "app_res.o"])
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if ok {
            println!("cargo:rustc-link-arg-bins={}", out.join("app_res.o").display());
        } else {
            println!("cargo:warning={windres} not found or failed: the program gets no icon");
        }
    } else {
        // Microsoft's tools.
        let ok = Command::new("rc.exe").current_dir(&out).args(["/nologo", "/fo", "app.res", "app.rc"]).status().map(|s| s.success()).unwrap_or(false);
        if ok {
            println!("cargo:rustc-link-arg-bins={}", out.join("app.res").display());
        } else {
            println!("cargo:warning=rc.exe not found or failed: the program gets no icon");
        }
    }
}
