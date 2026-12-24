use clap::{Parser, Subcommand, ValueEnum};

#[derive(Parser)]
#[command(
    version,
    disable_help_subcommand = true,
    args_conflicts_with_subcommands = true,
    about = "Fixed macOS shortcuts for Finder, system actions and Spaces",
    after_help = "Hotkeys (while running):
  Option+E       Open a new Finder window
  Option+I       Open System Settings
  Option+A       Open the Apple menu
  Option+L       Request screen lock
  Option+S       Put the whole Mac to sleep
  Left Option+N  Show monitor N and adjacent Spaces. Hold and tap Left/Right or J/L to switch.
  Hold Option+N  Tap I to focus target, with or without switching.
                 Successful focus ends selection immediately.

Either Option works for letters. Hold a letter to trigger once.
Release Option or N to end selection and cancel unsent steps.
For I, keep holding Option+N until focus moves.

Testing only: run --probe sends one F20 pair and stays in pass-through mode.
Only one run (including --probe) per user, shared with Homebrew services.

Each shortcut runs a fixed workflow. Custom bindings and scripts are outside scope.
Use Hammerspoon for custom actions. Group switches are not available.

Examples:
  win-keys --skill                After Homebrew install, ask your agent to start here
  win-keys --skill accessibility  輔助使用授權、服務驗證與排錯
  win-keys monitors               Find the number for each display"
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Option<Command>,
    /// Print an offline Markdown guide (default: index)
    #[arg(long, value_enum, value_name="TOPIC", num_args=0..=1, default_missing_value="index")]
    pub skill: Option<Skill>,
}

#[derive(Subcommand)]
pub enum Command {
    /// Run the keyboard service in the foreground
    Run {
        /// Test one tagged F20 down/up pair, then stay in pass-through mode
        #[arg(long)]
        probe: bool,
    },
    /// List shortcut numbers, display IDs, positions and names
    Monitors,
    /// Check this process only, without testing the background service
    Doctor,
}

#[derive(Clone, Copy, ValueEnum)]
pub enum Skill {
    Index,
    Accessibility,
    Hotkeys,
    Spaces,
    Service,
    Author,
}

impl Skill {
    pub fn guide(self) -> &'static str {
        match self {
            Self::Index => include_str!("../guides/index.md"),
            Self::Accessibility => include_str!("../guides/accessibility.md"),
            Self::Hotkeys => include_str!("../guides/hotkeys.md"),
            Self::Spaces => include_str!("../guides/spaces.md"),
            Self::Service => include_str!("../guides/service.md"),
            Self::Author => include_str!("../guides/author.md"),
        }
    }
}
