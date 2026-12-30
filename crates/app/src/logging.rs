use std::backtrace::Backtrace;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_LOG_BYTES: u64 = 512 * 1024;

struct FileLogger {
    log_path: PathBuf,
    lock: Mutex<()>,
}

static LOGGER: OnceLock<FileLogger> = OnceLock::new();

/// Initializes lightweight rotating file logging (`<logs_dir>/lolping.log`, capped at 512 KB with
/// one `.prev` backup) and installs a global panic hook writing diagnostics to `crash.log`.
/// Essential under `#![windows_subsystem = "windows"]` where stderr is detached.
pub fn init(logs_dir: &Path) {
    let _ = fs::create_dir_all(logs_dir);
    let log_path = logs_dir.join("lolping.log");
    let crash_path = logs_dir.join("crash.log");

    let _ = LOGGER.set(FileLogger {
        log_path: log_path.clone(),
        lock: Mutex::new(()),
    });

    std::panic::set_hook(Box::new(move |info| {
        let ts = epoch_secs();
        let loc = info
            .location()
            .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
            .unwrap_or_else(|| "unknown".into());
        let payload = if let Some(s) = info.payload().downcast_ref::<&str>() {
            (*s).to_string()
        } else if let Some(s) = info.payload().downcast_ref::<String>() {
            s.clone()
        } else {
            "non-string panic payload".into()
        };
        let bt = Backtrace::force_capture();
        let entry = format!(
            "=== lolPing CRASH @ unix:{ts} ===\nlocation: {loc}\nmessage: {payload}\nbacktrace:\n{bt}\n\n"
        );
        let _ = append_capped(&crash_path, entry.as_bytes(), MAX_LOG_BYTES);
        let _ = append_capped(
            &log_path,
            format!("[unix:{ts}] [FATAL] panic at {loc}: {payload}\n").as_bytes(),
            MAX_LOG_BYTES,
        );
    }));
}

pub fn log_info(msg: &str) {
    println!("{msg}");
    write_line("INFO", msg);
}

pub fn log_warn(msg: &str) {
    eprintln!("{msg}");
    write_line("WARN", msg);
}

fn write_line(level: &str, msg: &str) {
    let Some(logger) = LOGGER.get() else {
        return;
    };
    let Ok(_guard) = logger.lock.lock() else {
        return;
    };
    let ts = epoch_secs();
    let line = format!("[unix:{ts}] [{level}] {msg}\n");
    let _ = append_capped(&logger.log_path, line.as_bytes(), MAX_LOG_BYTES);
}

fn append_capped(path: &Path, bytes: &[u8], max_bytes: u64) -> std::io::Result<()> {
    if let Ok(meta) = fs::metadata(path)
        && meta.len() >= max_bytes
    {
        let prev = path.with_extension("prev.log");
        let _ = fs::remove_file(&prev);
        let _ = fs::rename(path, &prev);
    }
    let mut f = OpenOptions::new().create(true).append(true).open(path)?;
    f.write_all(bytes)
}

fn epoch_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}
