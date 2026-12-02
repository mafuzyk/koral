//! Narrow OS services. Terminal state and rendering remain shared.
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

pub mod clipboard;

#[cfg(windows)]
pub mod windows;

fn env_path(key: &str) -> Option<PathBuf> {
    std::env::var_os(key)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

pub fn user_home() -> Option<PathBuf> {
    env_path(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
}

pub fn config_root() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        env_path("APPDATA").or_else(|| user_home().map(|p| p.join("AppData/Roaming")))
    }
    #[cfg(not(windows))]
    {
        env_path("XDG_CONFIG_HOME").or_else(|| user_home().map(|p| p.join(".config")))
    }
}

pub fn cache_root() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        local_root().map(|p| p.join("cache"))
    }
    #[cfg(not(windows))]
    {
        env_path("XDG_CACHE_HOME")
            .or_else(|| user_home().map(|p| p.join(".cache")))
            .map(|p| p.join("koral"))
    }
}

pub fn state_root() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        local_root().map(|p| p.join("state"))
    }
    #[cfg(not(windows))]
    {
        env_path("XDG_STATE_HOME")
            .or_else(|| user_home().map(|p| p.join(".local/state")))
            .map(|p| p.join("koral"))
    }
}

#[cfg(windows)]
pub fn local_root() -> Option<PathBuf> {
    env_path("LOCALAPPDATA")
        .or_else(|| user_home().map(|p| p.join("AppData/Local")))
        .map(|p| p.join("koral"))
}

pub fn private_dir(path: &Path) -> io::Result<()> {
    fs::create_dir_all(path)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o700))?;
    }
    #[cfg(windows)]
    windows::protect_path(path, true)?;
    Ok(())
}

/// Unique temporary file, same directory, never truncate a competing writer's temp.
/// The destination remains intact on failure.
pub fn atomic_write(path: &Path, bytes: &[u8], private: bool) -> io::Result<()> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent)?;
    let name = path
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "missing file name"))?;
    let (temporary, mut file) = loop {
        let mut tmp = name.to_os_string();
        tmp.push(format!(
            ".tmp.{}.{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let temporary = parent.join(tmp);
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        if private {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        match options.open(&temporary) {
            Ok(file) => break (temporary, file),
            Err(err) if err.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(err) => return Err(err),
        }
    };
    let result = (|| {
        #[cfg(windows)]
        if private {
            windows::protect_path(&temporary, false)?;
        }
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temporary, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result
}

#[cfg(windows)]
pub fn default_shell() -> String {
    // Use full paths where possible; never rely on cmd.exe parsing a command string.
    for dir in std::env::var_os("PATH")
        .iter()
        .flat_map(|p| std::env::split_paths(p))
    {
        let path = dir.join("pwsh.exe");
        if path.is_file() {
            return path.to_string_lossy().into_owned();
        }
    }
    if let Some(path) = env_path("ProgramFiles")
        .map(|p| p.join("PowerShell/7/pwsh.exe"))
        .filter(|p| p.is_file())
    {
        return path.to_string_lossy().into_owned();
    }
    if let Some(path) = env_path("SystemRoot")
        .map(|p| p.join("System32/WindowsPowerShell/v1.0/powershell.exe"))
        .filter(|p| p.is_file())
    {
        return path.to_string_lossy().into_owned();
    }
    env_path("COMSPEC")
        .unwrap_or_else(|| PathBuf::from("cmd.exe"))
        .to_string_lossy()
        .into_owned()
}
