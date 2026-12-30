use std::path::{Component, Path, PathBuf};

/// Presence of this file next to the executable activates Portable Mode (matches Electron `main`).
pub const PORTABLE_MARKER: &str = "portable.txt";
/// Sibling folder next to the executable storing `config.toml`, `custom/`, and `logs/` in Portable Mode.
pub const PORTABLE_DATA_DIR_NAME: &str = "data";
/// Subfolder under `%APPDATA%` storing data in Installed Mode (preserves v1 config path).
pub const INSTALLED_APP_DIR_NAME: &str = "lolPing-rs";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunMode {
    Portable,
    Installed,
}

/// Resolved runtime paths for both Portable and Installed execution modes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppPaths {
    pub mode: RunMode,
    pub exe_dir: PathBuf,
    pub data_dir: PathBuf,
    pub config_path: PathBuf,
    pub custom_dir: PathBuf,
    pub logs_dir: PathBuf,
    pub assets_dir: PathBuf,
}

impl AppPaths {
    /// Detects runtime paths from the current OS environment.
    pub fn detect(dev_manifest_assets: Option<&Path>) -> Self {
        let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        let exe_dir = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(Path::to_path_buf))
            .unwrap_or_else(|| cwd.clone());
        let appdata = std::env::var_os("APPDATA")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from);
        let portable_env = std::env::var_os("LOLPING_PORTABLE_DIR")
            .or_else(|| std::env::var_os("PORTABLE_EXECUTABLE_DIR"))
            .filter(|v| !v.is_empty())
            .map(PathBuf::from);

        Self::resolve(
            &exe_dir,
            &cwd,
            appdata.as_deref(),
            portable_env.as_deref(),
            dev_manifest_assets,
        )
    }

    /// Pure deterministic path resolver (unit-testable across arbitrary directory layouts).
    ///
    /// Asset lookup priority:
    /// 1. `<exe_dir>/assets` (if valid) — ensures `cwd = C:\Windows\System32` or arbitrary cwd works.
    /// 2. `<cwd>/assets` (if valid) — supports `cargo run` from repo root or isolated test directories.
    /// 3. `dev_manifest_assets` (if provided and valid) — supports `cargo run` from subdirectories.
    /// 4. Fallback: `<exe_dir>/assets` (never points into `System32`).
    pub fn resolve(
        exe_dir: &Path,
        cwd: &Path,
        appdata: Option<&Path>,
        portable_env_override: Option<&Path>,
        dev_manifest_assets: Option<&Path>,
    ) -> Self {
        let (mode, data_dir) = if let Some(dir) = portable_env_override {
            (RunMode::Portable, dir.join(PORTABLE_DATA_DIR_NAME))
        } else if exe_dir.join(PORTABLE_MARKER).exists() {
            (RunMode::Portable, exe_dir.join(PORTABLE_DATA_DIR_NAME))
        } else {
            let installed = appdata
                .map(|a| a.join(INSTALLED_APP_DIR_NAME))
                .unwrap_or_else(|| exe_dir.join(PORTABLE_DATA_DIR_NAME));
            (RunMode::Installed, installed)
        };

        let exe_assets = exe_dir.join("assets");
        let cwd_assets = cwd.join("assets");
        let assets_dir = if is_valid_assets_dir(&exe_assets) {
            exe_assets
        } else if is_valid_assets_dir(&cwd_assets) {
            cwd_assets
        } else if let Some(dev_assets) = dev_manifest_assets
            && is_valid_assets_dir(dev_assets)
        {
            dev_assets.to_path_buf()
        } else {
            exe_assets
        };

        Self {
            mode,
            exe_dir: exe_dir.to_path_buf(),
            config_path: data_dir.join("config.toml"),
            custom_dir: data_dir.join("custom"),
            logs_dir: data_dir.join("logs"),
            data_dir,
            assets_dir,
        }
    }

    pub fn is_portable(&self) -> bool {
        self.mode == RunMode::Portable
    }

    /// Resolves a stored custom asset path (`file_path` or `file:<rel>` sound path).
    /// - Absolute paths (legacy v1 configs) are returned as-is for full backward compatibility.
    /// - Relative paths are resolved under `data_dir` with traversal segments stripped.
    pub fn resolve_custom_path(&self, stored: &str) -> PathBuf {
        let trimmed = stored.trim();
        if trimmed.is_empty() {
            return PathBuf::new();
        }
        let raw = Path::new(trimmed);
        if raw.is_absolute() {
            return raw.to_path_buf();
        }
        let normalized = trimmed.replace('\\', "/");
        let mut out = self.data_dir.clone();
        for comp in Path::new(&normalized).components() {
            if let Component::Normal(seg) = comp {
                out.push(seg);
            }
        }
        out
    }

    /// Copies a user-picked file into `<data_dir>/custom/<category>/<safe_id>.<ext>` and returns a
    /// portable forward-slash relative path (`custom/<category>/<safe_id>.<ext>`).
    pub fn store_custom_asset(
        &self,
        category: &str,
        id: &str,
        source_file: &Path,
    ) -> Result<String, String> {
        if !matches!(category, "pings" | "sprays" | "emotes" | "sounds") {
            return Err(format!("invalid custom asset category: {category}"));
        }
        if !source_file.is_file() {
            return Err(format!("source file not found: {}", source_file.display()));
        }
        let ext = source_file
            .extension()
            .and_then(|e| e.to_str())
            .map(|s| s.to_ascii_lowercase())
            .filter(|s| !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric()))
            .unwrap_or_else(|| "bin".into());
        let safe_id = sanitize_stem(id);
        let file_name = format!("{safe_id}.{ext}");
        let rel = format!("custom/{category}/{file_name}");
        let dst_dir = self.custom_dir.join(category);
        std::fs::create_dir_all(&dst_dir).map_err(|e| format!("create custom dir: {e}"))?;
        let dst = dst_dir.join(&file_name);

        let same_file = match (std::fs::canonicalize(source_file), std::fs::canonicalize(&dst)) {
            (Ok(a), Ok(b)) => a == b,
            _ => false,
        };
        if !same_file {
            std::fs::copy(source_file, &dst).map_err(|e| format!("copy custom asset: {e}"))?;
        }
        Ok(rel)
    }

    /// Extracts the filesystem path from a custom sound specification (`"file:<path>"`).
    pub fn resolve_custom_sound_path(&self, sound_spec: &str) -> Option<PathBuf> {
        let rest = sound_spec.strip_prefix("file:")?;
        let p = self.resolve_custom_path(rest);
        (!p.as_os_str().is_empty()).then_some(p)
    }
}

/// Sanitizes an identifier into a safe filename stem (`[A-Za-z0-9_-]`).
pub fn sanitize_stem(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let trimmed = cleaned.trim_matches('_');
    if trimmed.is_empty() {
        "asset".into()
    } else {
        trimmed.chars().take(64).collect()
    }
}

/// Checks whether a candidate `assets/` directory actually contains lolPing resources
/// (prevents picking an unrelated `assets/` folder from a random working directory).
pub fn is_valid_assets_dir(dir: &Path) -> bool {
    if !dir.is_dir() {
        return false;
    }
    dir.join("textures").join("generic_ping.png").is_file()
        || dir.join("sounds").join("Base.wav").is_file()
        || dir.join("emotes").is_dir()
}
