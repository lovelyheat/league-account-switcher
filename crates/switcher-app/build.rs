use std::path::Path;
use std::process::Command;

use rune_update::win_install::resources::Resources;

fn main() {
    println!("cargo:rerun-if-env-changed=SWITCHER_BUILD_COMMIT");
    let commit = std::env::var("SWITCHER_BUILD_COMMIT").ok().or_else(git_head).unwrap_or_default();
    if let Some(dir) = git(&["rev-parse", "--absolute-git-dir"]) {
        println!("cargo:rerun-if-changed={dir}/HEAD");
        println!("cargo:rerun-if-changed={dir}/refs/heads");
        println!("cargo:rerun-if-changed={dir}/packed-refs");
    }
    println!("cargo:rustc-env=SWITCHER_BUILD_COMMIT={commit}");
    if std::env::var("CARGO_CFG_TARGET_OS").is_ok_and(|os| os == "windows") {
        rune_update::win_install::resources::embed(
            &Resources::new(
                Path::new("assets/app-icon.ico"),
                Path::new("app.manifest"),
                "LeagueAccountSwitcher.exe",
                env!("CARGO_PKG_VERSION"),
            )
            .names("League Account Switcher", "League Account Switcher", env!("CARGO_PKG_AUTHORS")),
        )
        .expect("the icon, manifest and version embed");
    }
}

fn git_head() -> Option<String> {
    git(&["rev-parse", "HEAD"])
}

fn git(args: &[&str]) -> Option<String> {
    let out = Command::new("git").args(args).output().ok().filter(|o| o.status.success())?;
    Some(String::from_utf8(out.stdout).ok()?.trim().to_owned())
}
