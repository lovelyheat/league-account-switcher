# Privacy and security in detail

This is the full list behind the short version in the [README](../README.md): what the app does when you switch, what it keeps, and what it sends.

## How switching works

When you check "Stay signed in", Riot Client keeps your sign-in in `RiotGamesPrivateSettings.yaml`. The switcher checks which account the file belongs to before it saves a copy. That copy includes the session data Riot Client uses to sign you in.

Here is what happens when you choose Switch.

1. It decrypts the saved copy, checks the account identifier against the profile when both are available and locates Riot Client.
2. It asks before closing a running match, replacing an unsaved sign-in or restarting a client that already has the selected account signed in. Closing a match counts as leaving it. To keep an unsaved sign-in, cancel and add that account first.
3. It saves the current sign-in to the matching profile and asks Riot and League to close. It can force them to quit if they stay open. It reads the file again in case Riot changed it during shutdown.
4. It restores the selected account's file unless Riot already has a current copy for that account. It starts Riot Client and launches League by default. You can choose Riot Client alone in Settings.
5. It checks whether Riot Client accepts the sign-in. If it detects a rejection, it marks the sign-in as invalid and asks you to sign in again. Wait for Riot Client's home screen, then confirm the account in the switcher to save the replacement.

## What to know first

**Treat a saved sign-in as if you were still signed in.** Anyone using your Windows account can open the switcher and use it. Windows DPAPI does not protect you against malware running as you. Riot Client manages its own file outside the switcher's encrypted storage.

You enter your Riot password and verification codes in Riot Client. The switcher never reads, stores or sends them. It copies the whole sign-in file, but it never uploads that file or its session cookies.

## What stays on disk

The switcher's data folder is `%APPDATA%\LeagueAccountSwitcher`. The relative paths below start there.

| Data | Location | Protection |
| --- | --- | --- |
| One copy of Riot's sign-in file per account | `sessions\<id>.bin` | Each copy is encrypted with Windows DPAPI for your Windows user. |
| Riot IDs, player identifiers, nicknames, regions, levels, ranks, decay estimates and activity times | `accounts.json` | The switcher writes plain text. |
| Preferences, client paths and last reminder time | `prefs.json` | The switcher writes plain text. |
| Profile icons | `cache\icons\` | The switcher saves unencrypted PNG files. |
| Optional Riot Developer API key | Windows Credential Manager under `LeagueAccountSwitcher/riot-api-key` | Windows protects the key for your user. The switcher keeps it out of both JSON files. |
| Start with Windows, if you turn it on | The `LeagueAccountSwitcher` value under `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` | It holds only the path of the executable and `--tray`. |
| The sign-in being restored, while a switch writes it | A temporary file beside Riot Client's own | It is readable, like Riot's file, and is renamed into place at once. If the switcher is killed or the PC loses power at that moment, the file stays until the switcher next starts or changes a sign-in. |
| Riot Client's active sign-in | `%LOCALAPPDATA%\Riot Games\Riot Client\Data\RiotGamesPrivateSettings.yaml` | Riot controls this file. The switcher restores it in Riot's own format. |

## What the switcher sends

| Destination | When | Request data |
| --- | --- | --- |
| Riot Client and League Client at `127.0.0.1` on this PC | During live sync, account detection, refresh and checks after a switch | Each client receives its own lockfile password over HTTPS. The switcher requests the current session, player details, region and rank. It checks the certificate against Riot's bundled root. |
| Riot's regional and platform servers at `*.api.riotgames.com` | When you choose Refresh all accounts with a saved key, for profiles the local clients did not supply | The switcher sends the API key in the `X-Riot-Token` header. It looks up each game name and tag, then uses the player identifier Riot returns to request level, icon and rank. |
| Riot Data Dragon at `ddragon.leagueoflegends.com` | When the switcher needs an icon it has not cached | It requests the version list, then an image by version and icon number. |
| GitHub at `api.github.com` | When you choose Check for updates | It requests the latest release for this repository. If the build has a Git commit, it can also send the release tag and commit identifiers, including your build's commit, for comparison. |
| GitHub at `github.com` | When you open a release or download link | Your browser requests the release page or ZIP for the selected tag. |

The switcher identifies itself as `LeagueAccountSwitcher/1.0` in its internet requests. It sends no account details to GitHub and sends the API key only to Riot's API. Riot Client and League make their own network requests.

## Delete saved data

To remove one profile and its saved sign-in, select the trash icon and confirm Remove. The sign-in is deleted first. If Windows won't delete it, the profile stays so you can try again. Removing doesn't sign you out of Riot Client or cancel the sign-in with Riot. For a profile imported from the earlier Windows app, that app's own encrypted copy stays, and the switcher says so.

To clear all profiles, settings and cached icons, open Settings, choose Advanced and remove the Riot API key if you saved one. Turn off Start with Windows if you use it. Choose Exit from the tray icon and delete `%APPDATA%\LeagueAccountSwitcher`. If you used a prototype, also delete `%APPDATA%\LeagueAccountSwitcher.RunePrototype`. Import leaves the earlier app's files in `%LOCALAPPDATA%\LeagueAccountSwitcher`. Delete that folder only if you also want to erase the earlier app's data.

Sign out in Riot Client if you want to end its current session. If you enabled or tested alerts, Windows also retains a notification registration for the app. Clear any reminders that show account names in Notification Center.
