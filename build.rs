use std::env;
use std::path::{Path, PathBuf};
use std::process::Command;

fn find_rc_exe() -> Option<PathBuf> {
    // Check explicit Windows SDK path first (fast, no extra crate needed).
    let kits_bin = Path::new(r"C:\Program Files (x86)\Windows Kits\10\bin");
    if kits_bin.is_dir() {
        let mut versions: Vec<PathBuf> = std::fs::read_dir(kits_bin)
            .ok()?
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.join("x64").join("rc.exe").is_file())
            .collect();
        versions.sort();
        if let Some(latest) = versions.pop() {
            return Some(latest.join("x64").join("rc.exe"));
        }
    }
    Some(PathBuf::from("rc.exe"))
}

fn main() {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let manifest_path = manifest_dir.join("app.manifest");
    let rc_path = manifest_dir.join("app.rc");
    let ico_path = manifest_dir.join("assets").join("rustypdf.ico");

    println!("cargo:rerun-if-changed={}", manifest_path.display());
    println!("cargo:rerun-if-changed={}", rc_path.display());
    println!("cargo:rerun-if-changed={}", ico_path.display());

    let target = env::var("TARGET").unwrap_or_default();
    if target.contains("windows-msvc") {
        // Embed Windows 11 manifest directly via MSVC linker flags.
        println!("cargo:rustc-link-arg-bins=/MANIFEST:EMBED");
        println!(
            "cargo:rustc-link-arg-bins=/MANIFESTINPUT:{}",
            manifest_path.display()
        );
        println!("cargo:rustc-link-arg-bins=/MANIFESTUAC:NO");

        // Compile app.rc (app icon + VERSIONINFO) with Windows SDK rc.exe.
        let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
        let res_path = out_dir.join("app.res");
        let rc_exe = find_rc_exe().expect("rc.exe not found");
        let status = Command::new(&rc_exe)
            .args([
                "/nologo",
                "/fo",
                res_path.to_str().unwrap(),
                rc_path.to_str().unwrap(),
            ])
            .current_dir(&manifest_dir)
            .status()
            .expect("failed to invoke rc.exe");
        assert!(status.success(), "rc.exe failed to compile app.rc");
        println!("cargo:rustc-link-arg-bins={}", res_path.display());
    }
}
