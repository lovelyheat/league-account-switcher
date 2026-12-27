//! One-click switching. Riot Client keeps a "Stay signed
//! in" sign-in in `RiotGamesPrivateSettings.yaml`. A switch saves the sign-in that is there now
//! against the account it belongs to, closes Riot and League, writes the target's saved sign-in
//! back and starts Riot Client. Sign-ins stay on this PC, encrypted for this Windows user.
//!
//! Every check that can stop a switch (no saved sign-in, no client, a running match, a sign-in
//! that isn't saved anywhere) runs before anything is closed or written.

pub mod api;
pub mod icons;
pub mod launcher;
pub mod live;
pub mod paths;
pub mod tls;

use std::io;
use std::path::PathBuf;
use std::time::Duration;

pub use switcher_core::Ask;
use switcher_core::session::{Secret, SessionInfo, is_guid};
use switcher_core::{Account, AccountId};

use crate::data::prefs::LaunchTarget;
use crate::data::sessions::SessionStore;
use launcher::Launcher;

/// Riot and League processes a switch closes, in order. Nothing else is touched.
pub const PROCESSES: [&str; 9] = [
    "LeagueClientUxRender",
    "LeagueClientUx",
    "LeagueClient",
    GAME,
    "RiotClientUxRender",
    "RiotClientUx",
    "Riot Client",
    "RiotClientServices",
    "RiotClientCrashHandler",
];
pub const GAME: &str = "League of Legends";

/// Programs and files a switch touches. `System` is the real one; tests use `fake::Host`.
pub trait Host: Send + Sync {
    /// Names, without `.exe`, of the programs running in this Windows session.
    fn running(&self) -> Result<Vec<String>, String>;
    /// Asks the named programs' windows to close. True when any was asked.
    fn request_close(&self, names: &[&str]) -> bool;
    fn kill(&self, names: &[&str]);
    /// Riot's sign-in file, `None` when there is none. `exclusive` opens it only if no other
    /// program has it open, which shows Riot Client has let go of it.
    fn read(&self, exclusive: bool) -> io::Result<Option<Vec<u8>>>;
    fn write(&self, bytes: &[u8]) -> io::Result<()>;
    /// Removes the sign-in file and Riot's `.bak` copy of it.
    fn clear(&self) -> io::Result<()>;
    fn sleep(&self, d: Duration);
    /// Time since an arbitrary start, for timeouts.
    fn now(&self) -> Duration;
}

#[derive(Clone, Copy, Debug)]
pub struct Timing {
    /// How long a switch waits for programs to close and for the file to be released.
    pub timeout: Duration,
    /// How long windows get to close themselves before they are ended.
    pub close_grace: Duration,
}

impl Default for Timing {
    fn default() -> Timing {
        Timing { timeout: Duration::from_secs(10), close_grace: Duration::from_secs(3) }
    }
}

/// What the person has already agreed to for this switch.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Consent {
    pub close_match: bool,
    /// Replace the signed-in account that isn't saved, bound to the PUUID they were shown, so
    /// agreeing for one account never discards another.
    pub discard: Option<Option<String>>,
    pub restart: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Stop {
    /// The target has no saved sign-in yet.
    NoSignIn,
    Ask(Ask),
    Failed(String),
}

impl From<String> for Stop {
    fn from(e: String) -> Stop {
        Stop::Failed(e)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Switched {
    /// The target's PUUID, when its sign-in names it.
    pub puuid: Option<String>,
    /// `Secret::fingerprint` of the sign-in file left for Riot Client, to tell when it rewrites it.
    pub written: u64,
}

pub struct Riot<'a> {
    pub host: &'a dyn Host,
    pub launcher: &'a dyn Launcher,
    pub store: &'a SessionStore,
    /// Saved profiles, to find which one a sign-in belongs to.
    pub accounts: &'a [Account],
    pub timing: Timing,
    pub progress: &'a dyn Fn(&str),
}

const LOCKED: &str = "Riot's sign-in file is locked or not readable. Close Riot Client and try again.";

fn same_id(a: &AccountId, b: &AccountId) -> bool {
    a.0.eq_ignore_ascii_case(&b.0)
}

fn same_puuid(a: Option<&str>, b: &str) -> bool {
    a.is_some_and(|a| a.eq_ignore_ascii_case(b))
}

fn launch_arguments_label(target: LaunchTarget) -> &'static str {
    match target {
        LaunchTarget::League => "Launching League of Legends...",
        LaunchTarget::RiotClient => "Launching Riot Client...",
    }
}

impl Riot<'_> {
    fn report(&self, msg: impl AsRef<str>) {
        (self.progress)(msg.as_ref());
    }

    fn account(&self, id: &AccountId) -> Option<&Account> {
        self.accounts.iter().find(|a| same_id(&a.id, id))
    }

    /// Who a profile's sign-in should belong to: its saved sign-in's PUUID, else the one on
    /// record. A malformed PUUID counts as unknown.
    fn expected(&self, id: &AccountId) -> Option<String> {
        let saved = self.store.load(id).ok().flatten().and_then(|s| s.info().puuid);
        saved.or_else(|| self.account(id)?.puuid.clone()).filter(|p| is_guid(p))
    }

    fn owner_of(&self, puuid: &str) -> Option<AccountId> {
        self.accounts.iter().find(|a| same_puuid(a.puuid.as_deref(), puuid)).map(|a| a.id.clone())
    }

    fn running(&self) -> Result<Vec<String>, String> {
        self.host.running().map_err(|e| format!("{e} Nothing was closed."))
    }

    fn is_running(names: &[String], name: &str) -> bool {
        names.iter().any(|n| n.eq_ignore_ascii_case(name))
    }

    fn ensure_match_can_close(&self, consent: &Consent) -> Result<(), Stop> {
        if !consent.close_match && Self::is_running(&self.running()?, GAME) {
            return Err(Stop::Ask(Ask::CloseMatch));
        }
        Ok(())
    }

    /// Retries while Riot holds the file, up to the timeout.
    fn with_file<T>(&self, mut op: impl FnMut() -> io::Result<T>) -> Result<T, String> {
        let start = self.host.now();
        let mut delay = Duration::from_millis(50);
        loop {
            match op() {
                Ok(v) => return Ok(v),
                Err(_) if self.host.now() - start >= self.timing.timeout => return Err(LOCKED.into()),
                Err(_) => {}
            }
            self.host.sleep(delay);
            delay = (delay * 2).min(Duration::from_secs(1));
        }
    }

    fn read(&self, exclusive: bool) -> Result<Option<Secret>, String> {
        Ok(self.with_file(|| self.host.read(exclusive))?.map(Secret::new))
    }

    /// The sign-in Riot Client has saved right now, with who it belongs to.
    pub fn capture(&self) -> Result<(Secret, SessionInfo), String> {
        let session = self.read(false)?;
        match session.map(|s| (s.info(), s)) {
            Some((info, s)) if info.has_session => Ok((s, info)),
            _ => Err("Riot Client hasn't saved a sign-in. Sign in with \"Stay signed in\" checked and wait for the Riot Client home screen, then try again.".into()),
        }
    }

    fn back_up(&self, id: &AccountId, session: &Secret) -> Result<bool, String> {
        let live = session.info();
        if !live.has_session {
            return Ok(false);
        }
        if let Some(expected) = self.expected(id)
            && !same_puuid(live.puuid.as_deref(), &expected)
        {
            self.report("Riot Client is signed in to a different account, so the previous account's saved sign-in was left unchanged.");
            return Ok(false);
        }
        self.report("Saving the current account's sign-in...");
        self.store.save(id, session)?;
        Ok(true)
    }

    fn is_live_for_target(live: &SessionInfo, expected: Option<&str>, restarting: bool, changed: bool) -> bool {
        if !live.has_session {
            return false;
        }
        match expected {
            Some(e) => same_puuid(live.puuid.as_deref(), e),
            None => restarting && !changed && live.puuid.is_none(),
        }
    }

    /// Saves `session` against whichever profile it belongs to. Returns whether it was saved, and
    /// the session itself when it is the target's. A sign-in that belongs to no profile stops the
    /// switch unless the person agreed to replace that very sign-in.
    #[allow(clippy::too_many_arguments)]
    fn preserve(
        &self,
        session: Option<&Secret>,
        outgoing: Option<&AccountId>,
        target: Option<&AccountId>,
        target_expected: Option<&str>,
        restarting: bool,
        changed: bool,
        consent: &Consent,
    ) -> Result<(bool, Option<Secret>), Stop> {
        let Some(session) = session else { return Ok((false, None)) };
        let live = session.info();
        if !live.has_session {
            return Ok((false, None));
        }
        if let Some(t) = target
            && Self::is_live_for_target(&live, target_expected, restarting, changed)
            && self.back_up(t, session)?
        {
            return Ok((true, Some(session.clone())));
        }
        if let Some(owner) = live.puuid.as_deref().and_then(|p| self.owner_of(p))
            && self.back_up(&owner, session)?
        {
            let is_target = target.is_some_and(|t| same_id(t, &owner));
            return Ok((true, is_target.then(|| session.clone())));
        }
        if let Some(out) = outgoing {
            let fits = match self.expected(out) {
                Some(e) => same_puuid(live.puuid.as_deref(), &e),
                None => false,
            };
            if fits && self.back_up(out, session)? {
                return Ok((true, None));
            }
        }
        if consent.discard.as_ref() != Some(&live.puuid) {
            return Err(Stop::Ask(Ask::ReplaceUnsaved { puuid: live.puuid }));
        }
        Ok((false, None))
    }

    fn stop_clients(&self, consent: &Consent) -> Result<(), Stop> {
        let ours = |running: &[String]| -> Vec<&'static str> {
            PROCESSES
                .into_iter()
                .filter(|p| Self::is_running(running, p) && (consent.close_match || *p != GAME))
                .collect()
        };
        let any = |running: &[String]| PROCESSES.iter().any(|p| Self::is_running(running, p));
        let mut running = self.running()?;
        if !any(&running) {
            return Ok(());
        }
        let start = self.host.now();
        let asked = self.host.request_close(&ours(&running));
        while asked && self.host.now() - start < self.timing.close_grace && any(&running) {
            self.host.sleep(Duration::from_millis(100));
            running = self.running()?;
        }
        self.ensure_match_can_close(consent)?;
        let mut delay = Duration::from_millis(100);
        loop {
            running = self.running()?;
            if !any(&running) {
                return Ok(());
            }
            if !consent.close_match && Self::is_running(&running, GAME) {
                return Err(Stop::Ask(Ask::CloseMatch));
            }
            if self.host.now() - start >= self.timing.timeout {
                return Err(Stop::Failed(
                    "Riot Client or League of Legends did not close. Close it yourself and try again.".into(),
                ));
            }
            self.host.kill(&ours(&running));
            self.host.sleep(delay);
            delay = (delay * 2).min(Duration::from_secs(1));
        }
    }

    /// Saves the live sign-in, closes the clients, then reads the file again once Riot has let go
    /// of it, since Riot may refresh or clear it while closing. Returns the file as left, and the
    /// newest copy of the target's own sign-in seen on the way.
    fn close_preserving(
        &self,
        outgoing: Option<&AccountId>,
        target: Option<&AccountId>,
        target_expected: Option<&str>,
        restarting: bool,
        consent: &Consent,
    ) -> Result<(Option<Secret>, Option<Secret>), Stop> {
        let before = self.read(false)?;
        let (backed_up, mut latest) =
            self.preserve(before.as_ref(), outgoing, target, target_expected, restarting, false, consent)?;
        self.ensure_match_can_close(consent)?;
        self.report("Closing Riot and League clients...");
        self.stop_clients(consent)?;
        self.report("Waiting for Riot Client to release its files...");
        let after = self.read(true)?;
        if let Some(after) = &after {
            let changed = before.as_ref() != Some(after);
            if changed || !backed_up {
                let (_, post) =
                    self.preserve(Some(after), outgoing, target, target_expected, restarting, changed, consent)?;
                latest = post.or(latest);
            }
        }
        Ok((after, latest))
    }

    fn find_client(&self, client_override: Option<&str>) -> Result<PathBuf, String> {
        self.launcher.find_client(client_override).ok_or_else(|| {
            if client_override.is_some() { launcher::BAD_OVERRIDE } else { launcher::NOT_FOUND }.to_owned()
        })
    }

    /// Switches Riot Client to `target`'s saved sign-in. `current` is the profile last switched
    /// to, which may no longer be who is signed in.
    pub fn switch(
        &self,
        target: &Account,
        current: Option<&AccountId>,
        launch: LaunchTarget,
        client_override: Option<&str>,
        consent: &Consent,
    ) -> Result<Switched, Stop> {
        let name = target.riot_id();
        self.report(format!("Checking the saved sign-in for {name}..."));
        let saved = match self.store.load(&target.id) {
            Ok(Some(s)) if s.info().has_session => s,
            Ok(_) => return Err(Stop::NoSignIn),
            Err(e) => return Err(Stop::Failed(format!("{e} Sign in to {name} again to save it."))),
        };
        let client = self.find_client(client_override)?;
        self.ensure_match_can_close(consent)?;

        let on_record = target.puuid.clone().filter(|p| is_guid(p));
        let expected = match (saved.info().puuid, on_record) {
            (Some(s), Some(r)) if !same_puuid(Some(&s), &r) => {
                return Err(Stop::Failed(format!(
                    "The saved sign-in for {name} belongs to another account. Sign in to {name} again to replace it."
                )));
            }
            (s, r) => s.or(r),
        };
        let restarting = current.is_some_and(|c| same_id(c, &target.id));
        let outgoing = if restarting { None } else { current };

        let running = if consent.restart { Vec::new() } else { self.running()? };
        if PROCESSES.iter().any(|p| Self::is_running(&running, p)) {
            let live = self.read(false)?.map(|s| s.info()).unwrap_or_default();
            if live.has_session && expected.as_deref().is_some_and(|e| same_puuid(live.puuid.as_deref(), e)) {
                return Err(Stop::Ask(Ask::Restart));
            }
        }

        let (after, latest) =
            self.close_preserving(outgoing, Some(&target.id), expected.as_deref(), restarting, consent)?;
        let written = match after {
            Some(live) if Self::is_live_for_target(&live.info(), expected.as_deref(), restarting, false) => {
                self.back_up(&target.id, &live)?;
                self.report(format!("{name} is already signed in. Keeping the current sign-in."));
                live.fingerprint()
            }
            _ => {
                let restore = latest.unwrap_or(saved);
                self.report(format!("Restoring the sign-in for {name}..."));
                self.with_file(|| self.host.write(restore.bytes()))?;
                restore.fingerprint()
            }
        };
        self.report(launch_arguments_label(launch));
        self.launcher.start(&client, launch)?;
        self.report(format!("Switched to {name}."));
        Ok(Switched { puuid: expected, written })
    }

    /// Saves the live sign-in, closes the clients, clears the sign-in file and starts Riot Client
    /// on its sign-in screen, so a new account can be signed in without signing the old one out.
    /// Signing out in Riot Client would end the old account's saved sign-in too.
    pub fn fresh_sign_in(
        &self,
        current: Option<&AccountId>,
        client_override: Option<&str>,
        consent: &Consent,
    ) -> Result<(), Stop> {
        let client = self.find_client(client_override)?;
        self.ensure_match_can_close(consent)?;
        self.close_preserving(current, None, None, false, consent)?;
        self.report("Clearing the sign-in for a new sign-in...");
        self.with_file(|| self.host.clear())?;
        self.report("Launching Riot Client...");
        self.launcher.start(&client, LaunchTarget::League)?;
        self.report("Sign in with \"Stay signed in\" checked.");
        Ok(())
    }
}

/// The real Riot Client folder and this Windows session's programs.
pub struct System {
    file: PathBuf,
    session: Option<u32>,
    epoch: std::time::Instant,
}

impl System {
    pub fn new() -> System {
        let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_default();
        System {
            file: local.join(r"Riot Games\Riot Client\Data\RiotGamesPrivateSettings.yaml"),
            session: switcher_win::session_id(),
            epoch: std::time::Instant::now(),
        }
    }

    /// Clears readable sign-ins a killed app, this one or the earlier Windows app, left beside
    /// Riot's file. Only safe while no other copy of the app runs.
    pub fn clear_unfinished(&self) {
        if let (Some(dir), Some(stem)) = (self.file.parent(), self.file.file_stem().and_then(|s| s.to_str())) {
            crate::data::store::clear_unfinished(dir, Some(stem));
        }
    }

    /// `None` when Windows won't say which session this is: without that filter the command would
    /// reach other signed-in users' programs.
    fn tool(&self, exe: &str) -> Option<std::process::Command> {
        let session = self.session?;
        let root = std::env::var_os("SystemRoot").map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from);
        let mut cmd = rune::process::command(root.join("System32").join(exe));
        cmd.args(["/FI", &format!("SESSION eq {session}")]);
        Some(cmd)
    }

    fn taskkill(&self, names: &[&str], force: bool) -> bool {
        if names.is_empty() {
            return false;
        }
        let Some(mut cmd) = self.tool("taskkill.exe") else { return false };
        if force {
            cmd.arg("/F");
        }
        for n in names {
            cmd.args(["/IM", &format!("{n}.exe")]);
        }
        cmd.output().is_ok_and(|o| o.status.success())
    }
}

impl Host for System {
    fn running(&self) -> Result<Vec<String>, String> {
        let out = self
            .tool("tasklist.exe")
            .ok_or("Windows didn't say which session this app runs in.")?
            .args(["/FO", "CSV", "/NH"])
            .output()
            .map_err(|e| format!("Couldn't list running programs: {e}."))?;
        if !out.status.success() {
            return Err("Couldn't list running programs.".into());
        }
        Ok(parse_tasklist(&String::from_utf8_lossy(&out.stdout)))
    }

    fn request_close(&self, names: &[&str]) -> bool {
        self.taskkill(names, false)
    }

    fn kill(&self, names: &[&str]) {
        self.taskkill(names, true);
    }

    fn read(&self, exclusive: bool) -> io::Result<Option<Vec<u8>>> {
        use std::io::Read;
        use std::os::windows::fs::OpenOptionsExt;
        const SHARE_ALL: u32 = 0x1 | 0x2 | 0x4;
        let opened =
            std::fs::OpenOptions::new().read(true).share_mode(if exclusive { 0 } else { SHARE_ALL }).open(&self.file);
        let mut file = match opened {
            Ok(f) => f,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e),
        };
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes)?;
        Ok(Some(bytes))
    }

    fn write(&self, bytes: &[u8]) -> io::Result<()> {
        self.clear_unfinished();
        crate::data::store::write_atomic(&self.file, bytes)
    }

    fn clear(&self) -> io::Result<()> {
        self.clear_unfinished();
        for path in [self.file.clone(), self.file.with_extension("yaml.bak")] {
            match std::fs::remove_file(path) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
                _ => {}
            }
        }
        Ok(())
    }

    fn sleep(&self, d: Duration) {
        std::thread::sleep(d);
    }

    fn now(&self) -> Duration {
        self.epoch.elapsed()
    }
}

/// Program names, without `.exe`, from `tasklist /FO CSV /NH` rows.
pub fn parse_tasklist(csv: &str) -> Vec<String> {
    csv.lines()
        .filter_map(|l| l.trim().strip_prefix('"')?.split('"').next())
        .map(|n| {
            n.len().checked_sub(4).filter(|&i| n[i..].eq_ignore_ascii_case(".exe")).map_or(n, |i| &n[..i]).to_owned()
        })
        .collect()
}

/// Headless runs touch no programs or files.
pub struct Offline;

impl Host for Offline {
    fn running(&self) -> Result<Vec<String>, String> {
        Err("Headless runs don't look at running programs.".into())
    }
    fn request_close(&self, _: &[&str]) -> bool {
        false
    }
    fn kill(&self, _: &[&str]) {}
    fn read(&self, _: bool) -> io::Result<Option<Vec<u8>>> {
        Ok(None)
    }
    fn write(&self, _: &[u8]) -> io::Result<()> {
        Err(io::Error::other("Headless runs don't write Riot's files."))
    }
    fn clear(&self) -> io::Result<()> {
        Err(io::Error::other("Headless runs don't write Riot's files."))
    }
    fn sleep(&self, _: Duration) {}
    fn now(&self) -> Duration {
        Duration::ZERO
    }
}

#[cfg(test)]
pub mod fake {
    use std::collections::BTreeSet;
    use std::sync::Mutex;

    use super::*;

    type Hook = Box<dyn Fn(&mut World) + Send + Sync>;

    /// Riot and League processes plus Riot's sign-in file, on a virtual clock that `sleep` advances.
    #[derive(Default)]
    pub struct World {
        pub running: BTreeSet<String>,
        pub killed: BTreeSet<String>,
        pub close_requested: BTreeSet<String>,
        pub calls: Vec<&'static str>,
        pub exits_on_close: bool,
        pub ignores_kill: bool,
        pub file: Option<Vec<u8>>,
        pub bak: bool,
        /// The file can't be opened until this time.
        pub locked_until: Duration,
        pub now: Duration,
    }

    #[derive(Default)]
    pub struct Host {
        pub world: Mutex<World>,
        pub on_close: Mutex<Option<Hook>>,
        pub on_kill: Mutex<Option<Hook>>,
    }

    impl Host {
        pub fn with(f: impl FnOnce(&mut World)) -> Host {
            let h = Host::default();
            f(&mut h.world.lock().unwrap());
            h
        }

        pub fn on_close(&self, f: impl Fn(&mut World) + Send + Sync + 'static) {
            *self.on_close.lock().unwrap() = Some(Box::new(f));
        }

        pub fn on_kill(&self, f: impl Fn(&mut World) + Send + Sync + 'static) {
            *self.on_kill.lock().unwrap() = Some(Box::new(f));
        }

        pub fn w(&self) -> std::sync::MutexGuard<'_, World> {
            self.world.lock().unwrap()
        }

        fn locked(w: &World) -> io::Result<()> {
            if w.now < w.locked_until { Err(io::Error::from_raw_os_error(32)) } else { Ok(()) }
        }
    }

    impl super::Host for Host {
        fn running(&self) -> Result<Vec<String>, String> {
            Ok(self.w().running.iter().cloned().collect())
        }

        fn request_close(&self, names: &[&str]) -> bool {
            let mut w = self.w();
            let mut asked = false;
            for n in names {
                w.calls.push("close");
                w.close_requested.insert((*n).into());
                if let Some(hook) = self.on_close.lock().unwrap().as_ref() {
                    hook(&mut w);
                }
                if w.running.contains(*n) {
                    asked = true;
                    if w.exits_on_close {
                        w.running.remove(*n);
                    }
                }
            }
            asked
        }

        fn kill(&self, names: &[&str]) {
            let mut w = self.w();
            for n in names {
                w.calls.push("kill");
                if !w.running.contains(*n) {
                    continue;
                }
                w.killed.insert((*n).into());
                if let Some(hook) = self.on_kill.lock().unwrap().as_ref() {
                    hook(&mut w);
                }
                if !w.ignores_kill {
                    w.running.remove(*n);
                }
            }
        }

        fn read(&self, _: bool) -> io::Result<Option<Vec<u8>>> {
            let w = self.w();
            Self::locked(&w)?;
            Ok(w.file.clone())
        }

        fn write(&self, bytes: &[u8]) -> io::Result<()> {
            let mut w = self.w();
            Self::locked(&w)?;
            w.file = Some(bytes.to_vec());
            Ok(())
        }

        fn clear(&self) -> io::Result<()> {
            let mut w = self.w();
            Self::locked(&w)?;
            (w.file, w.bak) = (None, false);
            Ok(())
        }

        fn sleep(&self, d: Duration) {
            self.w().now += d;
        }

        fn now(&self) -> Duration {
            self.w().now
        }
    }
}

#[cfg(test)]
mod tests;
