use std::process::{Command, Output};

fn cli(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_win-keys"))
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn usage_describes_the_opt_in_probe() {
    for args in [&[][..], &["--help"]] {
        let out = cli(args);
        assert!(out.status.success());
        let message = String::from_utf8(out.stdout).unwrap();
        for word in [
            "run",
            "Option+E",
            "new Finder window",
            "Option+L",
            "Option+S",
            "Option+I",
            "Option+A",
            "Left/Right or J/L",
            "Tap I to focus target, with or without switching",
            "end selection and cancel unsent steps",
            "keep holding Option+N until focus moves",
            "lock",
            "--probe",
            "F20",
            "monitors",
            "doctor",
            "--version",
            "Only one run (including --probe) per user",
        ] {
            assert!(message.contains(word), "{word}");
        }
        assert!(!message.contains("focus-mode"));
        assert!(!message.contains("Add Shift"));
        let probe = message
            .lines()
            .find(|line| line.contains("--probe"))
            .unwrap();
        assert!(probe.contains("pass-through"));
    }
}

#[test]
fn version_matches_the_package() {
    let out = cli(&["--version"]);
    assert!(out.status.success());
    assert_eq!(
        out.stdout,
        concat!("win-keys ", env!("CARGO_PKG_VERSION"), "\n").as_bytes()
    );
}

#[test]
fn rejects_extra_arguments_without_starting_the_service() {
    for args in [
        &["run", "--other"][..],
        &["doctor", "--probe"],
        &["monitors", "--probe"],
        &["--probe"],
        &["focus-mode", "follow"],
    ] {
        let out = cli(args);
        assert_eq!(out.status.code(), Some(2));
        assert!(!out.stderr.is_empty());
        assert!(out.stdout.is_empty());
    }
}

#[test]
fn doctor_only_reports_this_process() {
    let out = cli(&["doctor"]);
    let message = String::from_utf8(out.stdout).unwrap();
    for field in [
        "scope=current-process",
        "executable=",
        "accessibility=",
        "post=",
        "service=untested",
    ] {
        assert!(message.contains(field), "{field}: {message}");
    }
    let allowed = message.contains("accessibility=true post=true");
    assert_eq!(out.status.code(), Some(if allowed { 0 } else { 1 }));
    if !allowed {
        assert!(
            String::from_utf8(out.stderr)
                .unwrap()
                .contains("Accessibility")
        );
    }
}

#[test]
fn guides_are_embedded_and_indexed() {
    let index = cli(&["--skill"]);
    assert!(index.status.success() && index.stderr.is_empty());
    assert_eq!(index.stdout, cli(&["--skill", "index"]).stdout);
    let topics = String::from_utf8(index.stdout).unwrap();
    for (topic, guide) in [
        ("accessibility", include_str!("../guides/accessibility.md")),
        ("hotkeys", include_str!("../guides/hotkeys.md")),
        ("spaces", include_str!("../guides/spaces.md")),
        ("service", include_str!("../guides/service.md")),
        ("author", include_str!("../guides/author.md")),
    ] {
        assert!(topics.contains(&format!("win-keys --skill {topic}")));
        let result = Command::new(env!("CARGO_BIN_EXE_win-keys"))
            .current_dir("/")
            .args(["--skill", topic])
            .output()
            .unwrap();
        assert!(result.status.success() && result.stderr.is_empty());
        assert_eq!(result.stdout, guide.as_bytes());
    }
    let help = String::from_utf8(cli(&["--help"]).stdout).unwrap();
    assert!(help.contains("win-keys --skill accessibility") && help.contains("Hammerspoon"));
}

#[test]
fn one_topic_covers_setup_verification_and_recovery() {
    let text = String::from_utf8(cli(&["--skill", "accessibility"]).stdout).unwrap();
    for step in [
        "realpath",
        "Privacy_Accessibility",
        "⌘⇧G",
        "brew services run",
        "brew services info",
        "tap=active mode=shortcuts",
        "⌥E",
        "access unavailable",
        "already running",
        "win-keys monitors",
    ] {
        assert!(text.contains(step), "{step}");
    }
    let author = String::from_utf8(cli(&["--skill", "author"]).stdout).unwrap();
    for link in [
        "github.com/andrew0928/win-keys",
        "facebook.com/andrew.blog.0928",
        "columns.chicken-house.net",
    ] {
        assert!(author.contains(link));
    }
}

#[test]
fn invalid_skills_never_run_commands() {
    for args in [
        &["--skill", "missing"][..],
        &["--skill", "index", "extra"],
        &["--skill", "author", "monitors"],
        &["doctor", "--skill"],
        &["--skill", "spaces", "run"],
        &["--skill", "--skill"],
    ] {
        let out = cli(args);
        assert_eq!(out.status.code(), Some(2), "{args:?}");
        assert!(!out.stderr.is_empty() && out.stdout.is_empty());
    }
}

#[test]
fn permission_guide_separates_formula_trust_from_system_consent() {
    let out = cli(&["--skill", "accessibility"]);
    assert!(out.status.success());
    let guide = String::from_utf8(out.stdout).unwrap();
    for marker in [
        "untrusted tap",
        "brew tap-info andrew0928/tools",
        "brew trust --formula andrew0928/tools/win-keys",
        "等待本人確認",
        "System & App Protection Override",
        "五項",
        "特定 App",
        "Cancel",
        "等待本人決定",
        "Agent 不代按",
        "勿自行擴權",
        "executable=",
        "tap=active mode=shortcuts",
        "快捷鍵待測",
    ] {
        assert!(guide.contains(marker), "missing {marker}");
    }
    assert!(!guide.contains("brew trust andrew0928/tools"));
    assert!(!guide.contains("HOMEBREW_NO_REQUIRE_TAP_TRUST"));
}
