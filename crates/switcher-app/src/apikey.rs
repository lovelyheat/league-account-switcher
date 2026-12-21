//! The optional Riot Developer API key, kept in the system credential store (Windows Credential
//! Manager, encrypted for the signed-in user) and never in the preferences file, the view or a log.
//! The store can block, so every call runs off the UI thread.

use rune::SecretString;
use rune::credentials::Credentials;

pub const SERVICE: &str = "LeagueAccountSwitcher.RunePrototype/riot-api-key";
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

/// Runs one operation against `store` and reports what it holds afterwards. A failed write leaves
/// the key the store held before.
pub fn run(store: &Credentials, op: KeyOp) -> KeyStatus {
    let held = |store: &Credentials| match store.read(SERVICE) {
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
        KeyOp::Remove => match store.delete(SERVICE) {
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
}
