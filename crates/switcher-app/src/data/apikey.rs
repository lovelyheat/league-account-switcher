//! The optional Riot Developer API key, kept in the system credential store (Windows Credential
//! Manager, encrypted for the signed-in user) and never in the preferences file, the view or a log.
//! The store can block, so every call runs off the UI thread.

use rune::SecretString;
use rune::credentials::{Credential, CredentialError, Credentials};

pub const SERVICE: &str = "LeagueAccountSwitcher/riot-api-key";
/// Where the key was kept before.
const OLD_SERVICE: &str = "LeagueAccountSwitcher.RunePrototype/riot-api-key";
const ACCOUNT: &str = "riot-api-key";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum KeyStatus {
    Checking,
    Missing,
    Saved,
    Failed(String),
}

impl KeyStatus {
    pub fn text(&self) -> String {
        match self {
            KeyStatus::Checking => "Checking Windows Credential Manager…".into(),
            KeyStatus::Missing => "No key saved.".into(),
            KeyStatus::Saved => "A key is saved in Windows Credential Manager.".into(),
            KeyStatus::Failed(e) => e.clone(),
        }
    }
}

pub enum KeyOp {
    Read,
    Save(SecretString),
    Remove,
}

/// The saved key. One under the earlier name moves to the current one first; if it can't, it is
/// still returned and the next read tries again.
pub fn read(store: &Credentials) -> Result<Option<Credential>, CredentialError> {
    if let Some(key) = store.read(SERVICE)? {
        return Ok(Some(key));
    }
    let Some(key) = store.read(OLD_SERVICE)? else { return Ok(None) };
    if store.write(SERVICE, ACCOUNT, key.secret()).is_ok() {
        store.delete(OLD_SERVICE).ok();
    }
    Ok(Some(key))
}

/// Runs one operation against `store` and reports what it holds afterwards. A failed write leaves
/// the key the store held before.
pub fn run(store: &Credentials, op: KeyOp) -> KeyStatus {
    let held = |store: &Credentials| match read(store) {
        Ok(Some(_)) => KeyStatus::Saved,
        Ok(None) => KeyStatus::Missing,
        Err(e) => KeyStatus::Failed(format!("Couldn't read the saved key: {e}")),
    };
    match op {
        KeyOp::Read => held(store),
        KeyOp::Save(key) => match key.expose_secret(|k| store.write(SERVICE, ACCOUNT, k.trim().as_bytes())) {
            Ok(()) => KeyStatus::Saved,
            Err(e) => KeyStatus::Failed(format!("Couldn't save the key: {e}")),
        },
        // The earlier name goes too, so a key that never moved can't come back.
        KeyOp::Remove => match store.delete(SERVICE).and_then(|_| store.delete(OLD_SERVICE)) {
            Ok(_) => KeyStatus::Missing,
            Err(e) => KeyStatus::Failed(format!("Couldn't remove the key: {e}")),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saving_and_removing_round_trips_through_the_store() {
        let store = Credentials::memory();
        assert_eq!(run(&store, KeyOp::Read), KeyStatus::Missing);
        assert_eq!(run(&store, KeyOp::Save(SecretString::from("  RGAPI-test  "))), KeyStatus::Saved);
        assert_eq!(store.read(SERVICE).unwrap().unwrap().secret(), b"RGAPI-test");
        assert_eq!(run(&store, KeyOp::Read), KeyStatus::Saved);
        assert_eq!(run(&store, KeyOp::Remove), KeyStatus::Missing);
        assert_eq!(store.read(SERVICE).unwrap(), None);
    }

    #[test]
    fn a_key_under_the_earlier_name_moves_and_stays_removed() {
        let store = Credentials::memory();
        store.write(OLD_SERVICE, ACCOUNT, b"RGAPI-old").unwrap();
        assert_eq!(run(&store, KeyOp::Read), KeyStatus::Saved);
        assert_eq!(store.read(SERVICE).unwrap().unwrap().secret(), b"RGAPI-old");
        assert_eq!(store.read(OLD_SERVICE).unwrap(), None);

        store.write(OLD_SERVICE, ACCOUNT, b"RGAPI-stale").unwrap();
        assert_eq!(read(&store).unwrap().unwrap().secret(), b"RGAPI-old", "the current key wins");
        assert_eq!(run(&store, KeyOp::Remove), KeyStatus::Missing);
        assert_eq!(run(&store, KeyOp::Read), KeyStatus::Missing);
    }
}
