#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

#[cfg(target_os = "windows")]
mod install;
#[cfg(target_os = "windows")]
mod pages;

fn main() {
    #[cfg(target_os = "windows")]
    std::process::exit(install::run());
    #[cfg(not(target_os = "windows"))]
    eprintln!("opencode-rune-setup installs OpenCode Infinite (Rune) on Windows; other systems use their own packages.");
}