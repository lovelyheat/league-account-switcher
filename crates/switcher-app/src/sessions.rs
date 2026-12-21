//! Saved Riot sign-ins, one encrypted file per profile in `sessions\<id>.bin` beside
//! `accounts.json`. Each file is encrypted with Windows DPAPI for the current user, with the same
//! entropy as the C# `AccountStore`, so files saved by the Windows app read here unchanged.

use std::fs;
use std::path::PathBuf;

use switcher_core::AccountId;
use switcher_core::session::Secret;

use crate::store::write_atomic;

pub const DIR: &str = "sessions";
const ENTROPY: &[u8] = b"LeagueAccountSwitcher.SessionStore.v1";

pub struct SessionStore {
    dir: Option<PathBuf>,
    memory: std::sync::Mutex<Vec<(AccountId, Vec<u8>)>>,
}

/// Profile ids become file names, so only plain ids are accepted.
fn safe(id: &AccountId) -> bool {
    (1..=64).contains(&id.0.len()) && id.0.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

impl SessionStore {
    pub fn at(dir: impl Into<PathBuf>) -> SessionStore {
        SessionStore { dir: Some(dir.into()), memory: Default::default() }
    }

    /// Keeps encrypted sign-ins in memory only: tests and headless runs.
    pub fn memory() -> SessionStore {
        SessionStore { dir: None, memory: Default::default() }
    }

    fn path(&self, id: &AccountId) -> Result<Option<PathBuf>, String> {
        if !safe(id) {
            return Err("This profile's id can't name a saved sign-in.".into());
        }
        Ok(self.dir.as_ref().map(|d| d.join(format!("{}.bin", id.0))))
    }

    pub fn save(&self, id: &AccountId, session: &Secret) -> Result<(), String> {
        if session.bytes().is_empty() {
            return Err("An empty sign-in can't be saved.".into());
        }
        let sealed = switcher_win::protect(session.bytes(), ENTROPY)?;
        match self.path(id)? {
            Some(path) => write_atomic(&path, &sealed).map_err(|e| format!("Couldn't save the sign-in: {e}.")),
            None => {
                let mut mem = self.memory.lock().unwrap();
                mem.retain(|(k, _)| k != id);
                mem.push((id.clone(), sealed));
                Ok(())
            }
        }
    }

    /// The saved sign-in, `Ok(None)` when there is none, or an error when one exists but can't be
    /// read or decrypted.
    pub fn load(&self, id: &AccountId) -> Result<Option<Secret>, String> {
        let sealed = match self.path(id)? {
            Some(path) => match fs::read(&path) {
                Ok(bytes) => bytes,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
                Err(e) => return Err(format!("Couldn't read the saved sign-in: {e}.")),
            },
            None => match self.memory.lock().unwrap().iter().find(|(k, _)| k == id) {
                Some((_, sealed)) => sealed.clone(),
                None => return Ok(None),
            },
        };
        switcher_win::unprotect(&sealed, ENTROPY).map(|plain| Some(Secret::new(plain)))
    }

    pub fn has(&self, id: &AccountId) -> bool {
        match self.path(id) {
            Ok(Some(path)) => path.is_file(),
            Ok(None) => self.memory.lock().unwrap().iter().any(|(k, _)| k == id),
            Err(_) => false,
        }
    }

    pub fn delete(&self, id: &AccountId) -> Result<(), String> {
        match self.path(id)? {
            Some(path) => match fs::remove_file(path) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                    Err(format!("Couldn't delete the saved sign-in: {e}."))
                }
                _ => Ok(()),
            },
            None => {
                self.memory.lock().unwrap().retain(|(k, _)| k != id);
                Ok(())
            }
        }
    }

    /// Copies an already-encrypted file the Windows app saved, after checking it decrypts.
    pub fn import_sealed(&self, id: &AccountId, sealed: &[u8]) -> Result<(), String> {
        let plain = Secret::new(switcher_win::unprotect(sealed, ENTROPY)?);
        self.save(id, &plain)
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("switcher-{name}-{}", std::process::id()));
        fs::remove_dir_all(&dir).ok();
        dir
    }

    fn id(s: &str) -> AccountId {
        AccountId(s.into())
    }

    #[test]
    fn sign_ins_are_encrypted_at_rest_and_round_trip() {
        let dir = scratch("sessions-roundtrip");
        let store = SessionStore::at(&dir);
        let secret = Secret::new(b"refresh_token: abc".to_vec());
        store.save(&id("p1"), &secret).unwrap();
        let on_disk = fs::read(dir.join("p1.bin")).unwrap();
        assert!(!on_disk.windows(3).any(|w| w == b"abc"), "plaintext must not reach the disk");
        assert_eq!(store.load(&id("p1")).unwrap(), Some(secret));
        assert!(store.has(&id("p1")));
        store.delete(&id("p1")).unwrap();
        assert_eq!(store.load(&id("p1")).unwrap(), None);
        store.delete(&id("p1")).unwrap();
    }

    #[test]
    fn a_corrupt_file_is_an_error_not_a_missing_sign_in() {
        let dir = scratch("sessions-corrupt");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("p1.bin"), b"garbage").unwrap();
        assert!(SessionStore::at(&dir).load(&id("p1")).is_err());
    }

    #[test]
    fn unsafe_ids_never_become_paths() {
        let store = SessionStore::at(scratch("sessions-unsafe"));
        for bad in ["", "..\\x", "a/b", "C:", &"x".repeat(65)] {
            assert!(store.save(&id(bad), &Secret::new(b"x".to_vec())).is_err(), "{bad:?}");
            assert!(store.load(&id(bad)).is_err());
            assert!(!store.has(&id(bad)));
        }
    }

    #[test]
    fn files_from_the_windows_app_import_unchanged() {
        let sealed = switcher_win::protect(b"psl: x", ENTROPY).unwrap();
        let store = SessionStore::memory();
        store.import_sealed(&id("1f8fa8b15a324db995a19c0dbcd51b07"), &sealed).unwrap();
        assert_eq!(store.load(&id("1f8fa8b15a324db995a19c0dbcd51b07")).unwrap().unwrap().bytes(), b"psl: x");
        assert!(store.import_sealed(&id("p2"), b"not dpapi").is_err());
    }
}
