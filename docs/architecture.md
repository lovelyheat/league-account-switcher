# Architecture

How the app is put together, for anyone working on it. The [README](../README.md) covers using it.

```text
Cargo.toml                    workspace and the pinned Rune revision
crates/
  switcher-core/              rules with no I/O
    src/                      ranks, regions, decay, list, profiles, sign-in parsing, switch states
    proofs/                   Kani proofs of the decay rules
  switcher-win/               DPAPI and the session id: the only unsafe code
  switcher-app/               the window and everything that touches the PC
    assets/                   app icon, rank emblems, flags, font, Riot's root certificate
    src/
      main.rs                 State, background jobs, the root view and the app spec
      accounts.rs             the accounts page: header, filters, cards, footer
      adding.rs               Add account: detection and saving
      switching.rs            switching, removing and importing
      syncing.rs              live sync, Refresh all and the sign-in watch
      settings.rs             the settings page
      tray.rs                 the tray icon, closing to it, and Start with Windows
      alerts.rs, updates.rs   decay notifications and the update check
      scenes.rs               fictional states for headless snapshots and tests
      ui/                     theme, type, icons, flags and shared controls
      riot/                   Riot Client switching, the local client APIs, TLS, Riot API, icons
      data/                   profiles, encrypted sign-ins, preferences, the API key
docs/                         this file, privacy details, building, and the README images
```

| Crate | Contents |
| --- | --- |
| `switcher-core` | Rank, region, decay badge, search and sort rules, plus profile validation (`profile`), the sign-in file reader (`session`) and the switch state machine (`switch`). It has no dependencies and does no I/O. |
| `switcher-win` | Windows DPAPI and the current session id: the only `unsafe` code. |
| `switcher-app` | A [Rune](https://github.com/anomalyco/rune) window with the account list, the switch flow and settings. It builds the `league-switcher` binary. |

The list holds the person's own saved profiles. A fresh install starts empty, with an **Add account** button. The ten fictional demo accounts appear only in headless scenes and tests, under a **DEMO DATA** tag, and are never saved.

Each card carries only what picking an account needs: the profile icon, the nickname or Riot ID, one dim line with the Riot ID under a nickname, the region and the level, then the Solo/Duo rank and emblem, any decay badge, and **Switch** or **Sign in**. The win/loss record and the last sync time are in tooltips; screen readers hear the queue and the record with the rank. **Sign in again** appears only when Riot Client turned a saved sign-in down, and an account with no synced details says **Never synced** where its rank would be. Only the Riot ID under a nickname truncates, so the region always shows. Regions carry a [Twemoji](https://github.com/jdecked/twemoji) flag (CC-BY 4.0, see `crates/switcher-app/assets/flags/NOTICE.md`) on cards and region chips. A region isn't a country, so each takes its main market's flag: EUW and EUNE share the EU flag, NA uses the US, OCE Australia, LAN Mexico, LAS Argentina and ME the UAE. Below 460 points wide the trash button moves up beside the name, so the rank and **Switch** still share a row. The header's caption shows only on an empty list, and the footer appears only once there is a last switch to name or a filter hides accounts.

## Saved accounts

A profile is a Riot ID, a region, an optional nickname of up to 32 characters, and the account's PUUID. Nothing is typed in to add one. **Add account** opens a panel with two steps: sign in to Riot Client with "Stay signed in" checked, then save the account it finds. While the panel is open the app checks every 2 seconds. It reads Riot Client and League Client for the signed-in account's Riot ID, region, level and rank, and it reads Riot's sign-in file to see whose sign-in is saved. It offers to save the account only when both name the same account. Otherwise the panel says what's missing:

- Nothing is signed in.
- Riot Client is signed in but hasn't saved the sign-in, usually because "Stay signed in" wasn't checked.
- A sign-in is saved but no client is open to say whose it is.

An account already saved, matched by PUUID or, for a profile without one, by Riot ID, is updated rather than duplicated, and it keeps its nickname unless a new one is given. Saving reads the sign-in file again and refuses if it changed accounts in the meantime. **Sign in to another account** saves the current sign-in to its profile, closes Riot and League, clears the sign-in file and opens Riot Client on its sign-in screen, so nobody signs out. It asks first if a match is running or if the signed-in account isn't saved.

The trash button asks first, in place on the card, with focus on **Cancel**, and deletes the profile's saved sign-in before the profile, so a deletion Windows refuses can be tried again. It never deletes the earlier Windows app's copy, but names the folder when there is one. Escape keeps the profile.

Profiles live in `%APPDATA%\LeagueAccountSwitcher\accounts.json`, beside `prefs.json`. Each change is written to a new sibling file, flushed and renamed over the old one; if that fails the list stays as it was. If `accounts.json` exists but can't be read, a banner says so and saving stays off so the file is never overwritten.

Earlier builds kept their data in `%APPDATA%\LeagueAccountSwitcher.RunePrototype`. On launch `data/migrate.rs` renames that folder, so everything in it moves together. If it can't be moved, because another copy of the app has a file open for example, that run keeps using it and the next launch tries again. A current folder that already holds accounts is never replaced. An API key saved under the earlier name moves the first time it is read.

**Import from the Windows app** appears on the empty list when `%LOCALAPPDATA%\LeagueAccountSwitcher\accounts.json` exists. It copies those profiles and their saved sign-ins, and only reads the Windows app's files.

## Saved sign-ins

Riot Client keeps a "Stay signed in" sign-in in `%LOCALAPPDATA%\Riot Games\Riot Client\Data\RiotGamesPrivateSettings.yaml`. The app saves a copy per profile in `sessions\<id>.bin`, encrypted with Windows DPAPI for the current user, with the same entropy as the earlier Windows app, so its sign-ins import unchanged. Files are written to a temporary sibling and renamed into place. For Riot's own file that sibling is readable, so `store::clear_unfinished` deletes any that a killed app left, at launch and before the file is written or cleared. Sign-ins never leave the PC, and no password is ever seen. The bytes are held in `session::Secret`, which never prints and is zeroed on drop. The only `unsafe` code is the DPAPI and session-id calls in `switcher-win`.

`session::parse` reads only whether the file holds a sign-in, its PUUID (a `sub` cookie, a PSL `sub`, or the `sub` claim of the `id_token`) and its region.

## Switching

`riot/mod.rs` does the switching. `riot/tests.rs` covers every case on a fake host with a virtual clock, plus a proptest over saved sign-ins, the live file, what Riot writes while closing, consent and file locks.

- **Switch** (a profile with a saved sign-in): checks the saved sign-in, finds Riot Client and checks for a running match first. Then it saves the live sign-in against whichever profile its PUUID names (else the profile last switched to, but only if its own sign-in or record carries the same PUUID), closes the nine Riot and League processes in this Windows session (window close first, then `taskkill /F` after 3 s, giving up after 10 s), reads the file again once no program has it open, saves anything Riot refreshed while closing, writes the target's sign-in back and starts `RiotClientServices.exe` with the **Open after a switch** setting. The account is marked as last switched to, with its PUUID.
- **Sign in** (a profile without one): the same saving and closing, then it clears the sign-in file and its `.bak` and starts Riot Client on its sign-in screen. Signing out inside Riot Client would end the outgoing account's saved sign-in, so the app never asks for that. Once the person signs in with "Stay signed in" and confirms the account, the sign-in is saved, unless its PUUID belongs to another profile.
- **Questions** stop the switch before anything is closed or written: a running match (**Close game and switch**), a signed-in account no profile has saved (**Switch anyway**, bound to that account's PUUID), or the target already signed in (**Restart**). A sign-in is never filed under a profile that can't be shown to own it, and a saved sign-in whose PUUID contradicts its profile is not restored. **Cancel** changes nothing, and isn't offered while files are changing.
- A failed restore offers **Try again**, **Sign in again** (for a saved sign-in Riot no longer accepts) and **Open settings**.

A second press of the same button does nothing, and another account's button asks to finish or cancel the open switch first. No profile can be removed while a sign-in is being changed, since the running step could save it back.

Below 560 points tall, the header and filters scroll with the list, so the cards and the switch panel keep room.

Decay badges count days on the local calendar, in the Windows time zone. The window redraws them when the local day changes.

After a switch the app watches for up to two minutes whether Riot Client accepts the restored sign-in. If the sign-in file holds no session on two checks running, or answers signed out for 30 seconds, the sign-in was turned down: it expired or was signed out elsewhere. The card then shows **Sign in again**, and a sign-in for that account opens. The old copy is kept until a new one is saved.

## Syncing

`riot/live.rs` reads the running clients. While **Sync the signed-in account** is on and Riot Client or League Client runs, the app asks them every 8 seconds who is signed in. It updates that profile's level, profile icon, region and Solo/Duo rank, matched by PUUID only. League Client is asked first, since only it knows the rank. Both are reached on `127.0.0.1` through their lockfiles. `riot/tls.rs` trusts only Riot's published root certificate (`crates/switcher-app/assets/certs/riotgames.der`) and refuses any other host, so the lockfile password can't be sent elsewhere. The session reply carries tokens; they are never read.

**Refresh all accounts** in the header syncs the signed-in account. With a Riot API key saved, it also refreshes every other profile through `riot/api.rs`, stopping if Riot limits the requests. Profiles never synced here take the Windows app's last known details, if it is installed. A change shown is saved at once; a sync that changes nothing only moves the sync time, saved every two minutes.

Profile icons come from Data Dragon (`ddragon.leagueoflegends.com`). They are cached as PNG files in `cache\icons` beside `accounts.json`, so each icon is downloaded once.

## Settings

The gear opens a quick menu over the list with the everyday switches. A press outside it, the gear or Escape closes it, and the press does nothing else. On a short window the menu scrolls. **Advanced** at its foot opens a page for the client locations, the Riot API key and updates. The back arrow or Escape returns to the list, which keeps its search, region filter, sort, selection and scroll position. Focus returns to the gear either way.

| Setting | Behaviour |
| --- | --- |
| Theme | System, Light or Dark. Applies at once. |
| Color ranks by tier | Off by default. Colours the rank line by tier. |
| Show wins and losses | Off by default. Adds the Solo/Duo record and win rate under the rank. When off, it is in the rank's tooltip. |
| Open after a switch | League of Legends or Riot Client only. Used when a switch starts Riot Client. |
| Riot Client program and League of Legends folder | On the Advanced page. Optional overrides, typed or chosen with the Windows file picker: a local drive path to `RiotClientServices.exe` or `LeagueClient.exe`, or the folder that holds it. An empty value clears the override. When it is empty, a switch finds Riot Client from `RiotClientInstalls.json` and the default `X:\\Riot Games\\Riot Client` folders. Syncing finds League Client's lockfile through the League Client path. |
| Sync the signed-in account | On by default. See [Syncing](#syncing). |
| Keep running when closed | Off by default. See [Tray](#tray). |
| Start with Windows | Off by default. Windows holds this one, not `prefs.json`. See [Tray](#tray). |
| Solo/Duo decay reminders | Off by default. See below. |
| Riot API key | On the Advanced page. Optional. See below. |

Each setting saves on its own as soon as it changes, to `%APPDATA%\LeagueAccountSwitcher\prefs.json` through `rune::prefs`. The write is atomic. If it fails, the app shows the error and keeps the last saved value. If one value in the file can't be read, only that setting falls back to its default.

### Tray

The tray icon is there while the app runs. A click opens the window. Its menu opens the window, switches to one of the 20 accounts used last, with the current one checked, or exits. Switching opens the window too, since a switch may ask a question. `sync_tray` hands the tray a new menu only when something in it changed.

With **Keep running when closed** on, closing the window hides it, and syncing and decay alerts carry on. Neither closing nor **Exit** quits while a sign-in is being changed. If the tray icon can't be set up, closing always quits, so the window can't be lost.

**Start with Windows** adds the app to this user's `Run` registry key with `--tray`, which starts it without a window. The switch shows what Windows says. If the person turned the app off in Task Manager, only they can turn it back on, and the menu says so. A release build rewrites its own entry at launch, so it follows the app to a new folder.

### Decay alerts

Turning on decay alerts registers the app with Windows notifications (an AppUserModelID under `HKCU\Software\Classes\AppUserModelId`). **Send a test** registers it too, then posts one silent toast. Nothing is registered before either.

While alerts are on and the list holds saved accounts, the app checks once an hour. It sends one silent, grouped notification when any account is 0 to 2 days from Solo/Duo decay, and at most one every 24 hours. The rule lives in `switcher_core::reminder`. It uses the rank last synced for each profile. Demo accounts never count.

### Riot API key

The key is kept in Windows Credential Manager, under `LeagueAccountSwitcher/riot-api-key`. It is never written to the settings file. The field is a secret input: the saved key is not read back into it, and it does not appear in the accessibility tree.

### Updates

**Check for updates** compares the newest GitHub release with the commit this build came from. It makes no network request until clicked. It opens release and download links only if they point to this repository's GitHub releases. `build.rs` records the commit from `git rev-parse HEAD`, or from `SWITCHER_BUILD_COMMIT` if set.

## Window and type

The app draws its own title bar with Rune's frame. Drag it to move the window, and double-click it to maximise or restore. The minimise, maximise and close buttons are Windows' own hit-test regions, so Snap Layouts, edge resizing and the system menu still work. Headless `--chrome` renders also draw macOS window buttons, because Rune shows both sets in previews. A real Windows window shows only the Windows buttons.

The UI is set in [DM Sans](https://github.com/googlefonts/dm-fonts) 4.004, the variable build from the official Google Fonts repository, bundled under the SIL Open Font License 1.1 (`crates/switcher-app/assets/fonts/DMSans-OFL.txt`). It replaced Source Sans 3 for a softer, wider, more contemporary look. Its optical-size axis follows the point size, and its large x-height lets the type scale run a pixel smaller. Weights stay between 400 and 600, so size and colour carry most of the hierarchy. DM Sans has no tabular figures, so numbers use its proportional ones.

## Build and run

Requirements: Rust 1.99 or newer with the MSVC toolchain, and the Visual Studio C++ build tools. The first build fetches Rune from GitHub at the revision pinned in the root `Cargo.toml`.

```sh
cargo test --workspace
cargo run -p switcher-app
```

Windows locks a running `league-switcher.exe`. To build while an older copy is open, set `CARGO_TARGET_DIR` to another folder, such as `target/alt`.

The Solo/Duo decay rules, badge severity and their day arithmetic are also proved with [Kani](https://github.com/model-checking/kani) 0.68.0 over every tier, division, LP value and date from 0001 to 9999. On Linux or WSL, run `bash crates/switcher-core/proofs/run.sh`. It prints `verify-decay: PASS` only when all three proofs hold and none passes trivially.

## One copy at a time

`main` claims a per-user instance before it moves or reads any data. A second launch brings the first window forward and exits, since two copies would overwrite each other's `accounts.json` and fight over Riot's file. If Windows names no data folder, the app opens with saving off rather than keeping sign-ins in memory.

## Release

`version` in the root `Cargo.toml` is the release version. `build.rs` embeds it with the icon and `app.manifest`. The C runtime is linked in (`.cargo/config.toml`), so a PC without the Visual C++ redistributable can run it. Release builds have no console, so use a debug build for headless output.

From a clean checkout of the commit to tag, `pwsh scripts/package.ps1` builds `publish/LeagueAccountSwitcher-win-x64.zip`. Keep that name: this app and the earlier Windows app both look for it. Tag that exact commit, because both compare commits rather than version numbers. A squash merge makes a new commit, so package after merging.

## Headless snapshots

The binary accepts Rune's headless flags, so it can render without opening a window:

```sh
target/debug/league-switcher --list-scenes
target/debug/league-switcher --snap out.png --scene rank --settle
target/debug/league-switcher --snap empty.png --scene empty --settle
target/debug/league-switcher --snap switch.png --scene switch-signin --settle --theme light
target/debug/league-switcher --snap narrow.png --scene switch-long --settle --size 420x400
target/debug/league-switcher --snap light.png --scene long-names --settle --theme light
target/debug/league-switcher --snap advanced.png --scene advanced --settle --size 420x400
```

`--theme dark` or `--theme light` sets the system appearance the scene sees.

The scenes are `default` (the demo list), `readme` (the README screenshot), `empty`, `profiles` (three fictional saved profiles), `add-unavailable`, `add-looking`, `add-idle`, `add-unnamed`, `add-unsaved`, `add-working`, `add-failed`, `add-match`, `add-replace`, `add-restart`, `add-saving`, `add-account`, `add-waiting`, `add-existing`, `remove-confirm`, `rename`, `load-error`, `switch-preparing`, `switch-long`, `switch-working`, `switch-signin`, `switch-unsaved`, `switch-match`, `switch-wrong`, `switch-failed`, `selected`, `rank`, `search`, `region`, `hidden-selection`, `no-matches`, `long-names`, `colored-ranks`, `record` (wins and losses on), `settings` (the quick menu), `settings-errors`, `advanced`, `advanced-filled` and `advanced-errors`. Headless runs use in-memory settings, profiles and credentials. They never touch the network or Windows notifications, never list processes, and never start Riot Client. Tests do the same, with a fake launcher that records starts and temporary `accounts.json` files.

## Bumping Rune

Rune is pre-release. Change `rev` in the root `Cargo.toml` to a newer commit on its `dev` branch, then run `cargo update -p rune -p rune-notify -p rune-update` and `cargo test --workspace`.
