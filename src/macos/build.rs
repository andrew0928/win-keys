//! Compile the small AppKit bridge into the CLI with the installed Apple tools.
use std::{env, path::PathBuf, process::Command};

fn main() {
    println!("cargo::rerun-if-changed=src/macos/space_row.h");
    println!("cargo::rerun-if-changed=src/macos/session_space.h");
    println!("cargo::rerun-if-changed=src/macos/display_api.h");
    println!("cargo::rerun-if-changed=src/macos/display_session.h");
    for name in [
        "display_session",
        "finder",
        "apple_menu",
        "settings",
        "monitors",
        "badge",
        "spaces",
    ] {
        compile(name);
    }
}

fn compile(name: &str) {
    let source = format!("src/macos/{name}.m");
    println!("cargo::rerun-if-changed={source}");
    println!("cargo::rerun-if-env-changed=MACOSX_DEPLOYMENT_TARGET");
    let object = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join(format!("{name}.o"));
    let arch = match env::var("CARGO_CFG_TARGET_ARCH").unwrap().as_str() {
        "aarch64" => "arm64",
        "x86_64" => "x86_64",
        _ => panic!("unsupported macOS architecture"),
    };
    let status = Command::new("/usr/bin/clang")
        .args([
            "-arch",
            arch,
            "-fobjc-arc",
            "-Os",
            "-Wall",
            "-c",
            &source,
            "-o",
        ])
        .arg(&object)
        .env(
            "MACOSX_DEPLOYMENT_TARGET",
            env::var("MACOSX_DEPLOYMENT_TARGET").unwrap_or_else(|_| "11.0".into()),
        )
        .status()
        .expect("install Xcode Command Line Tools to compile the AppKit bridge");
    assert!(status.success(), "could not compile {source}");
    println!("cargo::rustc-link-arg-bin=win-keys={}", object.display());
}
