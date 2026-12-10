//! Zet het programma-icoon (assets/icon.ico) als resource in de exe, zodat Verkenner,
//! snelkoppelingen en de taakbalk het tonen. Gebruikt rc.exe uit de Windows SDK; zonder
//! rc.exe bouwt alles gewoon, alleen zonder exe-icoon (het venstericoon zet main.rs zelf).

use std::path::{Path, PathBuf};

fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows")
        || std::env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("msvc")
    {
        return;
    }
    let Some(rc) = find_rc() else {
        println!("cargo:warning=rc.exe not found (Windows SDK); exe is built without icon");
        return;
    };
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let ico = manifest.join("assets").join("icon.ico");
    let rc_file = out.join("app.rc");
    let res = out.join("app.res");
    // Id 1 is wat Windows als eerste icoon van de exe neemt.
    let ico_str = ico.display().to_string().replace('\\', "\\\\");
    std::fs::write(&rc_file, format!("1 ICON \"{ico_str}\"\n")).unwrap();
    let status = std::process::Command::new(&rc).arg("/nologo").arg("/fo").arg(&res).arg(&rc_file).status();
    match status {
        Ok(s) if s.success() => println!("cargo:rustc-link-arg-bins={}", res.display()),
        other => println!("cargo:warning=rc.exe failed ({other:?}); exe is built without icon"),
    }
}

/// rc.exe uit `RC`, het PATH of de nieuwste Windows Kits-map.
fn find_rc() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("RC") {
        if Path::new(&p).is_file() {
            return Some(PathBuf::from(p));
        }
    }
    if let Some(path) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path) {
            let p = dir.join("rc.exe");
            if p.is_file() {
                return Some(p);
            }
        }
    }
    let base = PathBuf::from(r"C:\Program Files (x86)\Windows Kits\10\bin");
    let mut versions: Vec<PathBuf> = std::fs::read_dir(&base)
        .ok()?
        .flatten()
        .map(|e| e.path().join("x64").join("rc.exe"))
        .filter(|p| p.is_file())
        .collect();
    versions.sort();
    versions.pop()
}
