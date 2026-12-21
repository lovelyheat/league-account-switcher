# Build from source

Use 64-bit Windows 10 or 11 with Riot Client and League of Legends installed. Install Git, the current stable [Rust toolchain](https://rustup.rs/) for Windows x64 MSVC and the Visual Studio Build Tools with Desktop development with C++ and the Windows SDK.

Run these commands in PowerShell.

```powershell
git clone https://github.com/lovelyheat/league-account-switcher.git
cd league-account-switcher
cargo build --locked --release -p switcher-app --target x86_64-pc-windows-msvc --target-dir target
.\target\x86_64-pc-windows-msvc\release\league-switcher.exe
```

## Work on the code

The [architecture guide](architecture.md) describes the switch flow, data formats and tests.

| Crate | Responsibility |
| --- | --- |
| [switcher-core](../crates/switcher-core) | It matches profiles, parses sign-in data and calculates decay dates and reminders. |
| [switcher-app](../crates/switcher-app) | It draws the Rune window, saves data, controls the clients and makes network requests. |
| [switcher-win](../crates/switcher-win) | It calls Windows DPAPI and identifies the current Windows session. |

Run the workspace tests at the repository root. The live client test stays disabled by default.

```powershell
cargo test --workspace --locked
```

On a clean checkout, `pwsh scripts/package.ps1` builds `publish\LeagueAccountSwitcher-win-x64.zip` with the executable and asset notices. The script does not publish it.

The README images are drawn by `pwsh docs/images/src/render.ps1`.
