//! A log file in the app data folder, so there is something to read when things go wrong.

use std::path::Path;

const MAX_SIZE: u64 = 2 * 1024 * 1024;

pub fn init(app_dir: &Path) {
    let dir = app_dir.join("logs");
    if std::fs::create_dir_all(&dir).is_err() {
        return;
    }
    let path = dir.join("ciralaunch.log");
    if std::fs::metadata(&path).is_ok_and(|m| m.len() > MAX_SIZE) {
        let _ = std::fs::rename(&path, dir.join("ciralaunch.old.log"));
    }
    let Ok(file) = std::fs::OpenOptions::new().create(true).append(true).open(path) else {
        return;
    };
    let _ = env_logger::Builder::new()
        .filter_level(log::LevelFilter::Warn)
        .filter_module("ciralaunch_lib", log::LevelFilter::Info)
        .format_timestamp_secs()
        .target(env_logger::Target::Pipe(Box::new(file)))
        .try_init();
}
