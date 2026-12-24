// Run native Space regressions without a live event tap or TCC access.
use std::process::Command;

#[test]
fn release_never_raises_a_sibling_on_the_switched_display() {
    check("space-release");
}

#[test]
fn original_display_space_identity_gates_restoration() {
    check("session-space");
}

#[test]
fn space_indicator_rejects_stale_and_intermediate_rows() {
    check("space-row");
}

fn check(name: &str) {
    let binary =
        std::path::Path::new(env!("CARGO_BIN_EXE_win-keys")).with_file_name(format!("{name}-test"));
    let compiled = Command::new("/usr/bin/clang")
        .args([
            "-Wall",
            "-Werror",
            "-fobjc-arc",
            "-framework",
            "AppKit",
            "-framework",
            "ApplicationServices",
            "-framework",
            "Carbon",
            &format!("tests/{name}.m"),
            "-o",
        ])
        .arg(&binary)
        .status()
        .unwrap();
    assert!(compiled.success());
    assert!(Command::new(binary).status().unwrap().success());
}
