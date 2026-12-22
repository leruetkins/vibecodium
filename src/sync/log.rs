use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;

const LOG_LIMIT: u64 = 4 * 1024 * 1024;

/// Append-only diagnostic log for sync passes. A disabled log performs no
/// formatting and no file I/O.
pub struct Log {
    path: PathBuf,
    enabled: bool,
    file: Mutex<Option<File>>,
}

impl Log {
    pub fn new(path: PathBuf, enabled: bool) -> Self {
        if enabled {
            if fs::metadata(&path).is_ok_and(|metadata| metadata.len() > LOG_LIMIT) {
                let _ = fs::remove_file(&path);
            }
        }
        Self { path, enabled, file: Mutex::new(None) }
    }

    pub fn disabled() -> Self {
        Self { path: PathBuf::new(), enabled: false, file: Mutex::new(None) }
    }

    pub fn enabled(&self) -> bool {
        self.enabled
    }

    pub fn line(&self, args: fmt::Arguments<'_>) {
        if !self.enabled {
            return;
        }
        if let Some(parent) = self.path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let mut guard = self.file.lock().unwrap_or_else(|error| error.into_inner());
        if guard.is_none() {
            *guard = OpenOptions::new().create(true).append(true).open(&self.path).ok();
        }
        let Some(file) = guard.as_mut() else {
            return;
        };
        let now = time::OffsetDateTime::now_local().unwrap_or_else(|_| time::OffsetDateTime::now_utc());
        let _ = writeln!(
            file,
            "{:04}-{:02}-{:02} {:02}:{:02}:{:02}.{:03} {}",
            now.year(),
            u8::from(now.month()),
            now.day(),
            now.hour(),
            now.minute(),
            now.second(),
            now.millisecond(),
            args
        );
    }
}
