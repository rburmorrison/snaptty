use clap::CommandFactory as _;
use clap_complete::{Shell, generate};

use super::args::RawArgs;
use super::types::CompletionShell;

/// Generates a static shell completion script for `shell` as UTF-8 bytes.
#[must_use]
pub fn generate_completions(shell: CompletionShell) -> Vec<u8> {
    let mut command = RawArgs::command();
    let mut buffer = Vec::new();
    generate(to_clap_shell(shell), &mut command, "snaptty", &mut buffer);
    buffer
}

const fn to_clap_shell(shell: CompletionShell) -> Shell {
    match shell {
        CompletionShell::Bash => Shell::Bash,
        CompletionShell::Zsh => Shell::Zsh,
        CompletionShell::Fish => Shell::Fish,
        CompletionShell::Powershell => Shell::PowerShell,
    }
}
