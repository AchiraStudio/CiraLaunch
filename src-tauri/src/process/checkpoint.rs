//! The sessions in progress, kept on disk so a crash or power cut doesn't lose them.

use crate::state::ProcessIdentity;
use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Checkpoint {
    pub game_id: String,
    pub game_title: String,
    pub exe_path: String,
    pub start_time: u64,
    pub last_seen: u64,
}

/// Replaces the file with what is running now, or removes it when nothing is.
pub fn save<'a>(path: &Path, running: impl Iterator<Item = &'a ProcessIdentity>, now: u64) -> std::io::Result<()> {
    let list: Vec<Checkpoint> = running
        .filter(|i| i.start_time > 0)
        .map(|i| Checkpoint {
            game_id: i.game_id.clone(),
            game_title: i.game_title.clone(),
            exe_path: i.exe_path.clone(),
            start_time: i.start_time,
            last_seen: now,
        })
        .collect();
    if list.is_empty() {
        return remove(path);
    }
    // Written aside and renamed, so losing power mid-write can't leave half a file.
    let temp = path.with_extension("tmp");
    let mut file = std::fs::File::create(&temp)?;
    file.write_all(&serde_json::to_vec(&list)?)?;
    file.sync_all()?;
    std::fs::rename(&temp, path)
}

pub fn load(path: &Path) -> Vec<Checkpoint> {
    std::fs::read(path).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default()
}

pub fn remove(path: &Path) -> std::io::Result<()> {
    match std::fs::remove_file(path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// Whether the saved game is still running, given each process's name and start time. A process
/// that started after the checkpoint was last written is a different run.
pub fn still_running<'a>(saved: &Checkpoint, mut processes: impl Iterator<Item = (&'a str, u64)>) -> bool {
    let Some(exe) = Path::new(&saved.exe_path).file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    processes.any(|(name, started)| name.eq_ignore_ascii_case(exe) && started <= saved.last_seen)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::LaunchSource;

    fn identity(start_time: u64) -> ProcessIdentity {
        ProcessIdentity {
            pid: 1,
            exe_path: "d:/vodka/vodka.exe".into(),
            install_dir: String::new(),
            start_time,
            game_id: "gta".into(),
            game_title: "GTA".into(),
            launched_by: LaunchSource::AutoAttach,
            elevated: false,
            elevated_stop_flag: None,
            achievement_watcher_stop_flag: None,
        }
    }

    #[test]
    fn a_running_session_is_saved_and_cleared() {
        let path = std::env::temp_dir().join(format!("cira_checkpoint_{}.json", std::process::id()));
        save(&path, [identity(100)].iter(), 160).unwrap();
        let saved = load(&path);
        assert_eq!((saved[0].start_time, saved[0].last_seen), (100, 160));

        save(&path, std::iter::empty(), 200).unwrap();
        assert!(load(&path).is_empty());
        assert!(!path.exists());
    }

    #[test]
    fn only_the_same_run_counts_as_still_running() {
        let saved = Checkpoint {
            game_id: "gta".into(),
            game_title: "GTA".into(),
            exe_path: "d:/vodka/vodka.exe".into(),
            start_time: 100,
            last_seen: 160,
        };
        assert!(still_running(&saved, [("Vodka.exe", 100)].into_iter()));
        assert!(!still_running(&saved, [("vodka.exe", 500)].into_iter()));
        assert!(!still_running(&saved, [("other.exe", 100)].into_iter()));
    }
}
