//! Moves data saved under the app's earlier folder name to its current one, once, before anything
//! in it is opened.

use std::fs;
use std::path::{Path, PathBuf};

use crate::data::store;

/// The folder to use this run. The earlier one is renamed whole, so profiles, sign-ins, settings
/// and cached icons move together or not at all. If it can't be moved, say because another copy of
/// the app has a file open, it stays in use and the next launch tries again. A current folder that
/// already holds data is never replaced.
pub fn data_dir(old: &Path, new: &Path) -> PathBuf {
    if !old.is_dir() {
        return new.to_owned();
    }
    if new.exists() {
        // Only an empty folder can be removed.
        let empty = fs::remove_dir(new).is_ok();
        let only_old_has_accounts = old.join(store::FILE).exists() && !new.join(store::FILE).exists();
        if !empty && !only_old_has_accounts {
            return new.to_owned();
        }
    }
    match fs::rename(old, new) {
        Ok(()) => new.to_owned(),
        Err(_) => old.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A fresh parent with the old and new folder paths in it, neither created.
    fn dirs(name: &str) -> (PathBuf, PathBuf) {
        let root = std::env::temp_dir().join(format!("switcher-migrate-{name}-{}", std::process::id()));
        fs::remove_dir_all(&root).ok();
        fs::create_dir_all(&root).unwrap();
        (root.join("old"), root.join("new"))
    }

    fn fill(dir: &Path, text: &str) {
        fs::create_dir_all(dir.join("sessions")).unwrap();
        fs::write(dir.join(store::FILE), text).unwrap();
        fs::write(dir.join("prefs.json"), text).unwrap();
        fs::write(dir.join("sessions").join("p1.bin"), text).unwrap();
    }

    fn read(dir: &Path, file: &str) -> String {
        fs::read_to_string(dir.join(file)).unwrap()
    }

    #[test]
    fn everything_moves_once() {
        let (old, new) = dirs("moves");
        assert_eq!(data_dir(&old, &new), new, "a fresh install");
        fill(&old, "mine");
        assert_eq!(data_dir(&old, &new), new);
        assert!(!old.exists());
        for file in [store::FILE, "prefs.json", "sessions/p1.bin"] {
            assert_eq!(read(&new, file), "mine", "{file}");
        }
        assert_eq!(data_dir(&old, &new), new, "the next launch");
    }

    #[test]
    fn an_empty_current_folder_is_replaced_and_a_used_one_is_not() {
        let (old, new) = dirs("existing");
        fill(&old, "old");
        fs::create_dir_all(&new).unwrap();
        assert_eq!(data_dir(&old, &new), new);
        assert_eq!(read(&new, store::FILE), "old");

        fill(&old, "stale");
        assert_eq!(data_dir(&old, &new), new);
        assert_eq!(read(&new, store::FILE), "old", "current data wins");
        assert_eq!(read(&old, store::FILE), "stale", "and the other copy is left alone");
    }

    #[test]
    fn accounts_that_cannot_move_stay_in_use() {
        let (old, new) = dirs("stuck");
        fill(&old, "mine");
        fs::create_dir_all(&new).unwrap();
        fs::write(new.join("prefs.json"), "newer").unwrap();
        assert_eq!(data_dir(&old, &new), old, "a leftover folder without accounts doesn't hide them");
        assert_eq!(read(&old, store::FILE), "mine");
        assert_eq!(read(&new, "prefs.json"), "newer");
    }

    #[cfg(windows)]
    #[test]
    fn a_folder_in_use_moves_on_a_later_launch() {
        use std::os::windows::fs::OpenOptionsExt;
        let (old, new) = dirs("locked");
        fill(&old, "mine");
        let held = fs::OpenOptions::new().read(true).share_mode(0).open(old.join(store::FILE)).unwrap();
        assert_eq!(data_dir(&old, &new), old);
        assert!(!new.exists());
        drop(held);
        assert_eq!(data_dir(&old, &new), new);
        assert_eq!(read(&new, store::FILE), "mine");
    }
}
