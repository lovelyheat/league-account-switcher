# League Account Switcher

**Switch between your League of Legends accounts with one click.** Got a main, a smurf and a duo account? Sign in to each one once, and stop typing passwords every time you change.

<p align="center">
  <a href="https://github.com/lovelyheat/league-account-switcher/releases/latest/download/LeagueAccountSwitcher-win-x64.zip"><img src="docs/images/download.png" width="300" alt="Download for Windows"></a>
  <br>
  Free. For Windows 10 and 11 (64-bit).
</p>

<picture>
  <source media="(max-width: 600px)" srcset="docs/images/app-phone.png">
  <img src="docs/images/app.png" width="100%" alt="The app: a list of League accounts, some with nicknames like Main and Smurf. Each shows its region, level, rank, days until rank decay and a Switch button.">
</picture>

## Get started

### 1. Download and open

1. Click **Download for Windows** above.
2. Find the file in your Downloads folder. Right-click it and choose **Extract All**.
3. Open the new folder and double-click **LeagueAccountSwitcher**.

> [!NOTE]
> Windows may show a box saying **"Windows protected your PC"**. It does this for apps it doesn't know well. If you downloaded the app from this page, click **More info**, then **Run anyway**.

### 2. Add your accounts

1. In the app, click **Add account**.
2. Sign in to Riot Client like you always do, and tick **Stay signed in**.
3. When your account shows up in the app, click **Save account**.

<p align="center">
  <img src="docs/images/add.png" width="400" alt="The Add account box in the app. It has found an account on EUW, offers an optional nickname and has a Save account button.">
</p>

For your next account, click **Add account** again, then **Sign in to another account**. Do this once for each one.

> [!IMPORTANT]
> **Don't click "Sign out" in Riot Client.** That cancels the saved sign-in, and you'd have to sign in to that account again. To change accounts, use this app.

### 3. Click Switch

Click **Switch** next to the account you want. The app closes Riot Client and League, then opens them again on that account.

<p align="center">
  <img src="docs/images/switch.png" width="400" alt="One account in the list, nicknamed Smurf, with its rank, a pencil button and a Switch button.">
</p>

Want names like **Main** or **Smurf**? Click the **pencil** on an account. You can change the nickname any time.

If you're in a match, the app asks first, because switching closes the game.

## Don't lose LP to decay

If you're Diamond or higher and stop playing ranked, you start losing LP. Each account shows a small badge, so you can see which one needs a game.

| Badge | What it means |
| :-- | :-- |
| <img src="docs/images/decay-ok.png" width="124" alt="Green badge: Decay 12d"> | You have time. In this example, 12 days. |
| <img src="docs/images/decay-soon.png" width="124" alt="Yellow badge: Decay 2d"> | 2 days left. Play soon. |
| <img src="docs/images/decay-today.png" width="124" alt="Red badge: Decay today"> | Play today. A red badge also shows with 1 day left. |
| <img src="docs/images/decay-recheck.png" width="124" alt="Yellow badge: Recheck"> | The date has passed. Check this account in League. |
| <img src="docs/images/decay-unknown.png" width="124" alt="Grey badge: Decay, with no number"> | The app doesn't know the number of days yet. |

The number is an estimate from the last time the app saw that account. To update it, switch to the account and open League while the app is running.

**Want a reminder?** In Settings, turn on **Solo/Duo decay reminders**. Windows then shows a silent notification when an account has 2 days or less, at most once a day. The app has to be running.

## Switch from next to the clock

While the app is running, its icon sits by the Windows clock. Right-click it and pick an account. If you can't see the icon, click the **^** arrow there.

<p align="center">
  <img src="docs/images/tray.png" width="400" alt="A menu opened from the icon next to the Windows clock. It lists Open, five accounts with their region and rank, and Exit. The current account is ticked.">
</p>

In Settings you can also:

- Turn on **Keep running when closed**, so closing the window doesn't quit the app.
- Turn on **Start with Windows**, so it's ready when you turn on your PC.
- Turn on **Show wins and losses**, to see your Solo/Duo record under each rank.

## Is it safe?

- **The app never sees your password.** You type it into Riot Client, as always.
- **Your saved sign-ins stay on your PC.** They are encrypted for your Windows account.
- **Anyone using your Windows account can switch to your accounts.** Don't add accounts on a shared or public PC.
- **A virus on your PC could still get at them.** The encryption can't stop a harmful program that runs as you.
- **Riot hasn't approved this app.** Nobody can promise you won't get banned.

Here is what it does: it closes Riot Client and League, puts your saved sign-in back and opens them again. While they're open, it asks them who is signed in, plus that account's level and rank. It doesn't change the game, play for you or show you anything during a match.

[Read exactly what the app stores and sends](docs/privacy.md).

## Questions

<details>
<summary><b>It's asking me to sign in again. Why?</b></summary>
<br>

Riot no longer accepts the saved sign-in. That happens if you clicked "Sign out", and sometimes it just runs out. Click **Sign in** on that account and sign in with **Stay signed in** ticked. When you see Riot Client's home screen, go back to the app and click the **Yes, signed in as** button.

</details>

<details>
<summary><b>My account doesn't show up when I add it.</b></summary>
<br>

Wait until you see Riot Client's home screen. If it still doesn't show up, **Stay signed in** probably wasn't ticked. Click **Sign in to another account** and tick it this time.

</details>

<details>
<summary><b>My rank is missing or old.</b></summary>
<br>

Switch to that account and open League. The rank updates by itself while the app and League are both open.

</details>

<details>
<summary><b>Can I switch while I'm in a game?</b></summary>
<br>

Yes, but it closes the game, which counts as leaving the match. The app always asks you first.

</details>

<details>
<summary><b>I used the older version. Do I have to start over?</b></summary>
<br>

No. When you first open the new app, click **Import from the Windows app** before you add any accounts.

</details>

<details>
<summary><b>I got a new PC. Can I move my accounts?</b></summary>
<br>

No. Saved sign-ins only work on the PC where you made them. Add your accounts again on the new one.

</details>

## Update or remove

**To update:** in Settings, open **Advanced** and click **Check for updates**. If there's a new version, download and unzip it. Right-click the app's icon by the clock, click **Exit**, then open the new one. Your accounts stay.

**To remove:**

1. Click the **trash** button on each account. This deletes its saved sign-in.
2. In Settings, turn off **Start with Windows** if you turned it on.
3. Right-click the icon by the clock and click **Exit**.
4. Delete the app's folder.

Your Riot accounts aren't affected. To clear every last file, see [delete saved data](docs/privacy.md#delete-saved-data).

## Something not working?

[Report it here](https://github.com/lovelyheat/league-account-switcher/issues). Say what you clicked and what happened. You need a free GitHub account.

---

For developers: [build it yourself](docs/building.md) and [how the code works](docs/architecture.md).

<sub>League Account Switcher isn't endorsed by Riot Games and doesn't reflect the views or opinions of Riot Games or anyone officially involved in producing or managing Riot Games properties. Riot Games, League of Legends and the ranked emblems are trademarks or registered trademarks of Riot Games, Inc.</sub>
