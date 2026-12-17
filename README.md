<div align="center">
  <img src="assets/hero.png" width="100%" alt="League Account Switcher — Your accounts, one click apart. Windows x64." />
  <br /><br />
  <strong>Switch League accounts from your desktop or tray. See who needs a game before LP decays.</strong>
  <br />
  Sign in through Riot Client with 2FA as usual. The switcher saves the session without storing your password.
  <br /><br />
  <a href="https://github.com/lovelyheat/league-account-switcher/releases/latest/download/LeagueAccountSwitcher-win-x64.zip"><b>↓ Download for Windows x64</b></a> &nbsp; ✦ &nbsp;
  <a href="#download">Setup</a> &nbsp; ✦ &nbsp;
  <a href="#first-switch">First switch</a> &nbsp; ✦ &nbsp;
  <a href="#decay">Decay alerts</a> &nbsp; ✦ &nbsp;
  <a href="#updates">Updates</a> &nbsp; ✦ &nbsp;
  <a href="#faq">FAQ</a>
  <br /><br />
  <picture>
    <source media="(prefers-color-scheme: light)" srcset="assets/screenshot-light.png" />
    <img src="assets/screenshot-dark.png" width="824" alt="Four sample accounts. Moonlit is active on EUW. Ember has one day left before estimated decay and Blue Hour has two." />
  </picture>
  <br />
  <sub>WinUI 3 · Fictional accounts · <a href="assets/screenshot-light.png">Light theme</a> &nbsp;/&nbsp; <a href="assets/screenshot-dark.png">Dark theme</a></sub>
</div>

<a id="download"></a>

## 01 &nbsp; Download

**Windows 11 or Windows 10 version 2004 and newer · x64 · Riot Client and League of Legends installed**

[**↓ Download the latest Windows ZIP**](https://github.com/lovelyheat/league-account-switcher/releases/latest/download/LeagueAccountSwitcher-win-x64.zip) &nbsp; · &nbsp; [Release notes ↗](https://github.com/lovelyheat/league-account-switcher/releases/latest)

Extract **`LeagueAccountSwitcher-win-x64.zip`** into a new folder and run **`LeagueAccountSwitcher.exe`**. Keep the executable alongside its DLLs and assets. The portable package includes the .NET runtime.

<details>
<summary><b>Build the dev branch from source</b> · PowerShell</summary>

Install [Git for Windows](https://git-scm.com/download/win) and the [x64 .NET 8 SDK](https://dotnet.microsoft.com/download/dotnet/8.0). Open PowerShell in a folder where you want to keep the project.

```powershell
git clone --branch dev --single-branch https://github.com/lovelyheat/league-account-switcher.git
Set-Location league-account-switcher
dotnet publish src/LeagueAccountSwitcher/LeagueAccountSwitcher.csproj `
  -c Release -r win-x64 -p:Platform=x64 --self-contained true `
  -o publish/LeagueAccountSwitcher-win-x64
.\publish\LeagueAccountSwitcher-win-x64\LeagueAccountSwitcher.exe
```

Using Git lets the .NET SDK embed the commit ID that the updater compares against releases.

</details>

<a id="first-switch"></a>

## 02 &nbsp; Your first switch

> [!IMPORTANT]
> Check **Stay signed in** every time you sign in through Riot Client. Launch League once so Riot writes a session the switcher can save.

| Step | In the switcher | What to do |
| :--- | :--- | :--- |
| **01** | **Add Account → Capture Current Session** | Sign in to your first account in Riot Client. Check the detected Riot ID, give it a nickname if you like, then select **Save Account**. |
| **02** | **Add Account → Sign In to New Account** | Select **Open Clean Login**. Sign in to the next account through Riot Client, complete any 2FA prompt, then select **Capture New Session**. |
| **03** | **Switch** | Pick a saved account. The switcher closes the clients, restores that session, and launches League or Riot Client according to your settings. |

**Switch through the app instead of signing out in Riot Client.** Signing out can invalidate the saved session. The switcher asks before closing a running match or leaving an unsaved account.

## 03 &nbsp; Pick your next account

<img src="assets/ranks.png" width="100%" alt="Solo/Duo rank emblems from Iron through Challenger" />

| When you want to… | Try this |
| :--- | :--- |
| Find your duo account | Give it a nickname under **⋯ → Edit Details**. Search by nickname, Riot ID, or region. |
| Compare your climb | Sort by rank, level, name, or last used. Each synced card shows Solo/Duo rank, LP, wins, losses, and win rate. |
| Refresh an account | Use **Sync** with League open. Automatic sync reads the signed-in account without an API key. |
| Refresh signed-out accounts | Add an optional Riot Developer API key in Settings, then choose **Refresh All via Riot API** from the Sync menu. |
| Stay out of the way | Enable **Keep running in the tray when closed**. Right-click the lotus and pick an account. |
| Make ranks stand out | Choose System, Light, or Dark in Settings and turn on **Color rank text by tier**. |

<details>
<summary><b>See the tray menu</b> · Switch without opening the account list</summary>

<p align="center">
  <img src="assets/tray.png" width="760" alt="Windows tray menu listing account nicknames, regions and ranks, with a check beside the active account" />
</p>

</details>

<a id="decay"></a>

## 04 &nbsp; Keep an eye on decay

<img src="assets/decay-reminder.png" width="100%" alt="Example reminder. Ember may lose LP tomorrow and one other account is at risk." />

**Placed Diamond, Master, Grandmaster, and Challenger accounts** get a clock beside Solo/Duo. Hover over it for the estimated date. The countdown uses the last known League Client value. You can also enter the remaining days under **⋯ → Edit Details**.

| Badge | What it means |
| :--- | :--- |
| 🟢 **Decay 12d** | Three or more days remain. The number counts down each day. |
| 🟠 **Decay 2d** | Two days left. The account is now eligible for a reminder. |
| 🔴 **Decay 1d** / **Decay today** | One day or less remains. Check the timer in League before queuing. |
| ⚪ **Decay —** / **Recheck** | The count is missing or the estimate has passed. Sync the account to verify. |

**Settings → Solo/Duo decay alerts** is off by default. Turn it on for one silent, grouped reminder at most every 24 hours while the app is open or in the tray. In the example above, Ember and Blue Hour share one reminder. The League Client is the best place to confirm the exact deadline.

<a id="updates"></a>

## 05 &nbsp; Update on your terms

Choose **Settings → Check for updates**. This is the only time the updater contacts GitHub. It compares your build’s commit with the commit behind the latest stable release tag. A newer commit on a development branch alone won’t trigger an update.

1. If a newer release is available, select **Download ZIP** or **View release on GitHub**.
2. Right-click the tray icon and choose **Exit**. Closing the window may leave the app running.
3. Extract the ZIP into a fresh folder and run **LeagueAccountSwitcher.exe**. Your saved accounts and settings stay in your Windows profile.

There are no automatic checks, downloads, or installations. The comparison uses commit IDs. It sends no Riot credentials or account details to GitHub.

<a id="faq"></a>

## 06 &nbsp; Questions & troubleshooting

<details>
<summary><b>Where do my sessions live?</b></summary>

The switcher copies Riot’s saved session from `%LOCALAPPDATA%\Riot Games\Riot Client\Data\RiotGamesPrivateSettings.yaml`. It protects session copies and the optional API key with Windows DPAPI for your Windows user.

Account details, settings, and protected sessions live in `%LOCALAPPDATA%\LeagueAccountSwitcher\`. Keep that folder private. Removing it clears the switcher’s saved data.

</details>

<details>
<summary><b>Why is Riot asking me to sign in again?</b></summary>

A session can expire or be revoked. Sign in again through Riot Client with **Stay signed in** checked, launch League, then choose **⋯ → Re-capture Current Session** on the matching account. Complete any 2FA challenge in Riot Client.

</details>

<details>
<summary><b>Why is my rank missing?</b></summary>

Open League on the account you want to refresh and wait for the client to load. Select **Sync**. If the switcher cannot find the client, check the detected paths in Settings. You can override either path for a custom installation.

</details>

<details>
<summary><b>Does it interact with Vanguard?</b></summary>

The switcher works with saved Riot sessions and local client APIs. It does not modify Vanguard or read or write game memory.

</details>

<details>
<summary><b>How do I test and package a release?</b></summary>

Run the test suite from the repository root.

```powershell
dotnet test tests/LeagueAccountSwitcher.Tests -c Release -p:Platform=x64
```

Publish from a clean checkout of the commit you are tagging. Use the publish command in [Download](#download) with a fresh output directory, then archive the contents.

```powershell
Compress-Archive -Path publish/LeagueAccountSwitcher-win-x64/* `
  -DestinationPath publish/LeagueAccountSwitcher-win-x64.zip
```

Attach that exact filename to a stable GitHub release to enable **Download ZIP**. If the asset is missing, the updater still offers the release page.

</details>

---

<div align="center">
  <a href="https://github.com/lovelyheat/league-account-switcher/issues">Report an issue</a> &nbsp; ✦ &nbsp;
  <a href="https://github.com/lovelyheat/league-account-switcher/releases">Releases</a> &nbsp; ✦ &nbsp;
  <a href="#download">Back to download ↑</a>
</div>

<br />

<sub>League Account Switcher isn't endorsed by Riot Games and doesn't reflect the views or opinions of Riot Games or anyone officially involved in producing or managing Riot Games properties. Riot Games, League of Legends and the ranked emblems are trademarks or registered trademarks of Riot Games, Inc.</sub>
