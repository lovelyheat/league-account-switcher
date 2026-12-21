<div align="center">
  <img src="docs/images/hero.png" width="100%" alt="League Account Switcher — Your accounts, one click apart. Windows x64." />
  <br /><br />
  <strong>Switch League accounts in one click. See who needs a game before LP decays.</strong>
  <br />
  Sign in through Riot Client with 2FA as usual. The switcher saves the sign-in without ever seeing your password.
  <br /><br />
  <a href="#build">Build</a> &nbsp; ✦ &nbsp;
  <a href="#first-switch">First switch</a> &nbsp; ✦ &nbsp;
  <a href="#decay">Decay alerts</a> &nbsp; ✦ &nbsp;
  <a href="#updates">Updates</a> &nbsp; ✦ &nbsp;
  <a href="#faq">FAQ</a>
  <br /><br />
  <picture>
    <source media="(prefers-color-scheme: light)" srcset="docs/images/screenshot-light.png" />
    <img src="docs/images/screenshot-dark.png" width="824" alt="Six fictional accounts with their region flags, levels, Solo/Duo ranks and decay countdowns." />
  </picture>
  <br />
  <sub>Fictional accounts · <a href="docs/images/screenshot-light.png">Light theme</a> &nbsp;/&nbsp; <a href="docs/images/screenshot-dark.png">Dark theme</a></sub>
</div>

<a id="build"></a>

## 01 &nbsp; Build

**Windows 10 or 11 · x64 · Riot Client and League of Legends installed**

Install [Rust](https://rustup.rs) 1.99 or newer with the MSVC toolchain, the Visual Studio C++ build tools and [Git for Windows](https://git-scm.com/download/win). Then, in PowerShell:

```powershell
git clone https://github.com/lovelyheat/league-account-switcher.git
Set-Location league-account-switcher
cargo build --release -p switcher-app
.\target\release\league-switcher.exe
```

Building from a Git checkout lets the updater compare your build's commit with releases. Already using the earlier Windows app? Choose **Import from the Windows app** on the empty list to bring over your accounts and their saved sign-ins.

<a id="first-switch"></a>

## 02 &nbsp; Your first switch

> [!IMPORTANT]
> Check **Stay signed in** every time you sign in through Riot Client. Without it, Riot doesn't keep a sign-in the switcher can save.

| Step | In the switcher | What to do |
| :--- | :--- | :--- |
| **01** | **Add account** | Sign in to Riot Client. The switcher finds the account on its own and shows its Riot ID, region and level. Add a nickname if you like, then select **Save account**. |
| **02** | **Add account → Sign in to another account** | The switcher keeps the current account's sign-in if it's saved here, then opens a clean Riot Client sign-in screen. Sign in to the next account, complete any 2FA prompt, then select **Save account**. |
| **03** | **Switch** | Pick a saved account. The switcher closes the clients, restores that sign-in and starts League or Riot Client, as set in Settings. |

**Switch here instead of signing out in Riot Client.** Signing out ends the saved sign-in. The switcher asks before closing a running match or replacing a sign-in it hasn't saved.

## 03 &nbsp; Pick your next account

<img src="docs/images/ranks.png" width="100%" alt="Solo/Duo rank emblems from Iron through Challenger" />

| When you want to… | Try this |
| :--- | :--- |
| Find your duo account | Search by nickname, Riot ID or region, or pick a region chip. |
| Compare your climb | Sort by last used, rank, level or name. Hover a rank for wins, losses and win rate. |
| Keep details current | Leave **Sync the signed-in account** on. While Riot Client or League runs, the signed-in account's level, icon and rank update by themselves. |
| Refresh signed-out accounts | Save a Riot Developer API key in **Settings → Riot API**, then select the refresh button at the top of the list. |
| Make ranks stand out | Choose System, Light or Dark in Settings and turn on **Color rank text by tier**. |

If Riot stops accepting a saved sign-in, the card says so and offers **Sign in again**.

<a id="decay"></a>

## 04 &nbsp; Keep an eye on decay

<img src="docs/images/decay-reminder.png" width="100%" alt="Example reminder. Ember may lose LP tomorrow and one other account is at risk." />

**Placed Diamond, Master, Grandmaster and Challenger accounts** get a countdown under their rank. Hover over it for the estimated date. It counts down from the last value League Client reported.

| Badge | What it means |
| :--- | :--- |
| **Decay 12d** | Three or more days remain. The number counts down each day. |
| **Decay 2d** | Two days left. The account now counts toward a reminder. |
| **Decay 1d** / **Decay today** | One day or less remains. Check the timer in League before queuing. |
| **Decay —** / **Recheck** | The count is missing or the estimate has passed. Open League on that account to sync it. |

**Settings → Decay alerts** is off by default. Turn it on for one silent, grouped Windows notification at most every 24 hours while the switcher is open. League Client is the best place to confirm the exact deadline.

<a id="updates"></a>

## 05 &nbsp; Update on your terms

Choose **Settings → About & updates → Check for updates**. That is the only time the switcher contacts GitHub. It compares your build's commit with the commit behind the latest release and links to the release if yours is older. There are no automatic checks, downloads or installs, and nothing about your accounts is sent.

<a id="faq"></a>

## 06 &nbsp; Questions & troubleshooting

<details>
<summary><b>Where do my sign-ins live?</b></summary>

Riot Client keeps its sign-in in `%LOCALAPPDATA%\Riot Games\Riot Client\Data\RiotGamesPrivateSettings.yaml`. The switcher saves a copy per account, encrypted with Windows DPAPI for your Windows user, in `%APPDATA%\LeagueAccountSwitcher\sessions\`. Your accounts and settings sit beside it. The optional API key is kept in Windows Credential Manager. Sign-ins never leave your PC, and no password is ever stored. The API key is sent only to Riot's own API, when you refresh all accounts.

</details>

<details>
<summary><b>Why is Riot asking me to sign in again?</b></summary>

A sign-in can expire or be ended elsewhere. The switcher notices when Riot turns a saved sign-in down and shows **Sign in again** on that card. Sign in through Riot Client with **Stay signed in** checked, and the new sign-in is saved for next time.

</details>

<details>
<summary><b>Why is my rank missing?</b></summary>

Rank comes from League Client. Open League on that account and wait for it to load. If the switcher can't find League, set its path in **Settings → Riot Client & League**.

</details>

<details>
<summary><b>Does it interact with Vanguard?</b></summary>

No. The switcher works with saved Riot sign-ins and the clients' local APIs. It doesn't touch Vanguard or read or write game memory.

</details>

<details>
<summary><b>How do I run the tests?</b></summary>

```powershell
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
```

The decay rules are also proved with Kani on Linux or WSL: `bash crates/switcher-core/proofs/run.sh`. See [docs/architecture.md](docs/architecture.md) for how the project fits together.

</details>

---

<div align="center">
  <a href="https://github.com/lovelyheat/league-account-switcher/issues">Report an issue</a> &nbsp; ✦ &nbsp;
  <a href="https://github.com/lovelyheat/league-account-switcher/releases">Releases</a> &nbsp; ✦ &nbsp;
  <a href="#build">Back to build ↑</a>
</div>

<br />

<sub>League Account Switcher isn't endorsed by Riot Games and doesn't reflect the views or opinions of Riot Games or anyone officially involved in producing or managing Riot Games properties. Riot Games, League of Legends and the ranked emblems are trademarks or registered trademarks of Riot Games, Inc.</sub>
