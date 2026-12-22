//! Local settings and profile storage. No telemetry or remote service.
use super::native::last_error;
use std::{
    env, fs::{self, File, OpenOptions}, io::{Read, Write},
    os::windows::ffi::OsStrExt, path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};
use windows_sys::Win32::Storage::FileSystem::{MoveFileExW, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH};
use witcher1_combo_assist::{profile::Profile, settings::Preferences};

const MAX_JSON_BYTES: u64 = 1024 * 1024;

pub struct Storage { directory: PathBuf }

impl Storage {
    pub fn new() -> Result<Self, String> {
        let root = env::var_os("LOCALAPPDATA").ok_or("LOCALAPPDATA is unavailable.")?;
        let directory = PathBuf::from(root).join("Witcher1ComboAssist").join("Rust");
        fs::create_dir_all(&directory).map_err(|e| format!("Create settings directory: {e}"))?;
        Ok(Self { directory })
    }

    fn settings_path(&self) -> PathBuf { self.directory.join("settings.json") }
    fn profile_path(&self) -> PathBuf { self.directory.join("cursor-profile.json") }
    pub fn location(&self) -> String { self.directory.display().to_string() }

    pub fn load_preferences(&self) -> Result<Preferences, String> {
        let Some(text) = read_optional(&self.settings_path())? else { return Ok(Preferences::default()); };
        let prefs: Preferences = serde_json::from_str(&text).map_err(|e| format!("Settings: {e}"))?;
        prefs.validate()?;
        Ok(prefs)
    }

    pub fn save_preferences(&self, prefs: &Preferences) -> Result<(), String> {
        prefs.validate()?;
        let json = serde_json::to_string_pretty(prefs).map_err(|e| e.to_string())?;
        atomic_write(&self.settings_path(), &json)
    }

    pub fn load_profile(&self, force_default: bool) -> Result<(Profile, &'static str), String> {
        if !force_default {
            if let Some(text) = read_optional(&self.profile_path())? {
                return Ok((Profile::from_json(&text)?, "custom local profile"));
            }
        }
        Ok((Profile::bundled()?, "built-in profile"))
    }

    pub fn save_profile(&self, profile: &Profile) -> Result<(), String> {
        atomic_write(&self.profile_path(), &profile.to_json()?)
    }
}

fn read_optional(path: &Path) -> Result<Option<String>, String> {
    let file = match File::open(path) {
        Ok(file) => file,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("Read local file: {e}")),
    };
    let mut text = String::new();
    file.take(MAX_JSON_BYTES + 1).read_to_string(&mut text).map_err(|e| e.to_string())?;
    if text.len() as u64 > MAX_JSON_BYTES {
        return Err("Local JSON file exceeds size limit.".into());
    }
    Ok(Some(text))
}

fn wide_path(path: &Path) -> Vec<u16> {
    path.as_os_str().encode_wide().chain(std::iter::once(0)).collect()
}

fn atomic_write(path: &Path, text: &str) -> Result<(), String> {
    let nonce = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
    let temporary = path.with_extension(format!("{}.{}.tmp", std::process::id(), nonce));
    let mut file = OpenOptions::new().create_new(true).write(true).open(&temporary).map_err(|e| e.to_string())?;
    let result = (|| {
        file.write_all(text.as_bytes()).map_err(|e| e.to_string())?;
        file.write_all(b"\n").map_err(|e| e.to_string())?;
        file.sync_all().map_err(|e| e.to_string())?;
        drop(file);
        // Same-directory replacement, like the Python atomic writer.
        if unsafe { MoveFileExW(wide_path(&temporary).as_ptr(), wide_path(path).as_ptr(),
            MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH) } == 0 {
            return Err(last_error("Replace local file"));
        }
        Ok(())
    })();
    let _ = fs::remove_file(temporary);
    result
}
