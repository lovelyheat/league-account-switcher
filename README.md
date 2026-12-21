<img src="docs/images/hero.png" width="100%" alt="League Account Switcher for Windows x64">

League Account Switcher lets you move between your League of Legends accounts on one Windows PC without typing your password each time. You sign in through Riot Client. The switcher keeps an encrypted copy of each sign-in and shows your accounts, regions and Solo/Duo ranks in one list.

**Version 2.0.0 has no release yet.** [Build it from source](#build-and-run-on-windows) to try it. The latest GitHub release, v1.12.17, is the earlier C# app. The new executable is unsigned. This version still needs an end-to-end test with a real Riot sign-in.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/screenshot-dark.png">
  <img src="docs/images/screenshot-light.png" width="860" alt="The account list with fictional players, region filters, ranks and Solo/Duo decay estimates">
</picture>

## How switching works

When you check "Stay signed in", Riot Client keeps your sign-in in `RiotGamesPrivateSettings.yaml`. The switcher checks which account the file belongs to before it saves a copy. That copy includes the session data Riot Client uses to sign you in.

Here is what happens when you choose Switch.

1. It decrypts the saved copy, checks the account identifier against the profile when both are available and locates Riot Client.
2. It asks before closing a running match, replacing an unsaved sign-in or restarting a client that already has the selected account signed in. Closing a match counts as leaving it. To keep an unsaved sign-in, cancel and add that account first.
3. It saves the current sign-in to the matching profile and asks Riot and League to close. It can force them to quit if they stay open. It reads the file again in case Riot changed it during shutdown.
4. It restores the selected account's file unless Riot already has a current copy for that account. It starts Riot Client and launches League by default. You can choose Riot Client alone under Settings, Riot Client & League.
5. It checks whether Riot Client accepts the sign-in. If it detects a rejection, it marks the sign-in as invalid and asks you to sign in again. Wait for Riot Client's home screen, then confirm the account in the switcher to save the replacement.

## Privacy and security

**Treat a saved sign-in as if you were still signed in.** Anyone using your Windows account can open the switcher and use it. Windows DPAPI does not protect you against malware running as you. Riot Client manages its own file outside the switcher's encrypted storage.

You enter your Riot password and verification codes in Riot Client. The switcher never reads, stores or sends them. It copies the whole sign-in file, but it never uploads that file or its session cookies.

### What stays on disk

The switcher's data folder is `%APPDATA%\LeagueAccountSwitcher`. The relative paths below start there.

| Data | Location | Protection |
| --- | --- | --- |
| One copy of Riot's sign-in file per account | `sessions\<id>.bin` | Each copy is encrypted with Windows DPAPI for your Windows user. |
| Riot IDs, player identifiers, nicknames, regions, levels, ranks, decay estimates and activity times | `accounts.json` | The switcher writes plain text. |
| Preferences, client paths and last reminder time | `prefs.json` | The switcher writes plain text. |
| Profile icons | `cache\icons\` | The switcher saves unencrypted PNG files. |
| Optional Riot Developer API key | Windows Credential Manager under `LeagueAccountSwitcher/riot-api-key` | Windows protects the key for your user. The switcher keeps it out of both JSON files. |
| Start with Windows, if you turn it on | The `LeagueAccountSwitcher` value under `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` | It holds only the path of the executable and `--tray`. |
| Riot Client's active sign-in | `%LOCALAPPDATA%\Riot Games\Riot Client\Data\RiotGamesPrivateSettings.yaml` | Riot controls this file. The switcher restores it in Riot's own format. |

### What the switcher sends

| Destination | When | Request data |
| --- | --- | --- |
| Riot Client and League Client at `127.0.0.1` on this PC | During live sync, account detection, refresh and checks after a switch | Each client receives its own lockfile password over HTTPS. The switcher requests the current session, player details, region and rank. It checks the certificate against Riot's bundled root. |
| Riot's regional and platform servers at `*.api.riotgames.com` | When you choose Refresh all accounts with a saved key, for profiles the local clients did not supply | The switcher sends the API key in the `X-Riot-Token` header. It looks up each game name and tag, then uses the player identifier Riot returns to request level, icon and rank. |
| Riot Data Dragon at `ddragon.leagueoflegends.com` | When the switcher needs an icon it has not cached | It requests the version list, then an image by version and icon number. |
| GitHub at `api.github.com` | When you choose Check for updates | It requests the latest release for this repository. If the build has a Git commit, it can also send the release tag and commit identifiers, including your build's commit, for comparison. |
| GitHub at `github.com` | When you open a release or download link | Your browser requests the release page or ZIP for the selected tag. |

The switcher identifies itself as `LeagueAccountSwitcher/1.0` in its internet requests. It sends no account details to GitHub and sends the API key only to Riot's API. Riot Client and League make their own network requests.

### Delete saved data

To remove one profile and its saved sign-in, select the trash icon and confirm Remove. This leaves your Riot account and the current Riot Client session alone.

To clear all profiles, settings and cached icons, open Settings, select Riot API and choose Remove if you saved a key. Turn off Start with Windows if you use it. Choose Exit from the tray icon and delete `%APPDATA%\LeagueAccountSwitcher`. If you used a prototype, also delete `%APPDATA%\LeagueAccountSwitcher.RunePrototype`. Import leaves the earlier app's files in `%LOCALAPPDATA%\LeagueAccountSwitcher`. Delete that folder only if you also want to erase the earlier app's data.

Sign out in Riot Client if you want to end its current session. If you enabled or tested alerts, Windows also retains a notification registration for the app. Clear any reminders that show account names in Notification Center.

## Build and run on Windows

Use 64-bit Windows 10 or 11 with Riot Client and League of Legends installed. Install Git, the current stable [Rust toolchain](https://rustup.rs/) for Windows x64 MSVC and the Visual Studio Build Tools with Desktop development with C++ and the Windows SDK.

Run these commands in PowerShell.

```powershell
git clone https://github.com/lovelyheat/league-account-switcher.git
cd league-account-switcher
cargo build --locked --release -p switcher-app --target x86_64-pc-windows-msvc --target-dir target
.\target\x86_64-pc-windows-msvc\release\league-switcher.exe
```

### Import accounts from the earlier app

Import before adding your first account. The empty list offers "Import from the Windows app" if it finds `%LOCALAPPDATA%\LeagueAccountSwitcher\accounts.json`. It copies profiles and available saved sign-ins. Use the same Windows user that saved them. If a row says Sign in, follow the prompts in Riot Client and confirm the account in the switcher.

### Add and switch accounts

1. Choose Add account. Sign in through Riot Client with "Stay signed in" checked. Complete any verification Riot requests.
2. Check the detected account, enter a nickname if you want one and choose Save account.
3. Open Add account again and choose Sign in to another account. The switcher saves the current sign-in and clears Riot's active file before it opens the sign-in screen. **Avoid signing out in Riot Client between accounts.** Signing out can invalidate the saved copy.
4. Sign in to the second account with "Stay signed in" checked and save it. Choose Switch beside the first account to return to it.

## Using the account list

- Search by Riot ID, nickname or region. Filter by region or sort by last use, rank, level or name.
- Live sync runs by default and needs no API key. Open League Client to sync Solo/Duo rank. For profiles that have never synced here, Refresh accounts can use the earlier app's last known details. Save a key under Settings, Riot API to enable Refresh all accounts for signed-out profiles.
- Diamond and higher accounts show Solo/Duo decay estimates based on the last known rank data. Check League Client for the deadline if a badge says Recheck. Optional decay alerts group accounts due today or in the next two days into one silent Windows reminder at most every 24 hours.
- Under Appearance, choose Light, Dark or System and set whether rank text uses tier colors.

### Tray and startup

Right-click the tray icon to switch to one of your last 20 accounts, open the window or exit. The current account has a check mark.

Two settings under Riot Client & League are off by default. "Keep running in the tray when closed" hides the window instead of quitting, so live sync and reminders continue. "Start with Windows" opens the switcher in the tray when you sign in to Windows. If you turned it off in Task Manager, turn it back on there.

## Updates

Open Settings, About & updates and choose Check for updates. The switcher compares commits. It never downloads or installs an update on its own. Until version 2 has a release, update your checkout and repeat the build command above.

## Troubleshooting

| Problem | What to try |
| --- | --- |
| Add account keeps waiting. | Open Riot Client and wait for its home screen. If you skipped "Stay signed in", choose Sign in to another account and check it this time. |
| The switcher cannot find a client. | Under Settings, Riot Client & League, set the path to `RiotClientServices.exe` or the League folder containing `LeagueClient.exe`. Clear stale paths to retry automatic detection. |
| Riot's sign-in file is locked. | Finish your match, close League and Riot Client and retry. |
| Refresh stops before it reaches every account. | If Riot rejected the key, replace it in Settings. If Riot limited requests, wait before retrying. |

## Development

The [architecture guide](docs/architecture.md) describes the switch flow, data formats and tests.

| Crate | Responsibility |
| --- | --- |
| [switcher-core](crates/switcher-core) | It matches profiles, parses sign-in data and calculates decay dates and reminders. |
| [switcher-app](crates/switcher-app) | It draws the Rune window, saves data, controls the clients and makes network requests. |
| [switcher-win](crates/switcher-win) | It calls Windows DPAPI and identifies the current Windows session. |

Run the workspace tests at the repository root. The live client test stays disabled by default.

```powershell
cargo test --workspace --locked
```

On a clean checkout, `pwsh scripts/package.ps1` builds `publish\LeagueAccountSwitcher-win-x64.zip` with the executable and asset notices. The script does not publish it.

<sub>League Account Switcher isn't endorsed by Riot Games and doesn't reflect the views or opinions of Riot Games or anyone officially involved in producing or managing Riot Games properties. Riot Games, League of Legends and the ranked emblems are trademarks or registered trademarks of Riot Games, Inc.</sub>
