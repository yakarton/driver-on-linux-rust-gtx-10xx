use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Результат выполнения внешней команды.
pub struct Output {
    pub success: bool,
    pub stdout: String,
    pub stderr: String,
}

impl Output {
    /// stdout и stderr вместе — удобно для поиска подстроки.
    pub fn combined(&self) -> String {
        format!("{}\n{}", self.stdout, self.stderr)
    }
}

/// Запустить программу и захватить вывод. `None`, если бинарник не найден.
pub fn capture<P: AsRef<OsStr>>(program: P, args: &[&str]) -> Option<Output> {
    let out = Command::new(program.as_ref()).args(args).output().ok()?;
    Some(Output {
        success: out.status.success(),
        stdout: String::from_utf8_lossy(&out.stdout).trim().to_string(),
        stderr: String::from_utf8_lossy(&out.stderr).trim().to_string(),
    })
}

/// Найти исполняемый файл в PATH.
pub fn which(bin: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path) {
        let candidate = dir.join(bin);
        if candidate.is_file() {
            return Some(candidate);
        }
        #[cfg(windows)]
        {
            let exe = dir.join(format!("{bin}.exe"));
            if exe.is_file() {
                return Some(exe);
            }
        }
    }
    None
}

pub fn home() -> PathBuf {
    if let Some(home) = std::env::var_os("HOME") {
        return PathBuf::from(home);
    }
    if let Some(profile) = std::env::var_os("USERPROFILE") {
        return PathBuf::from(profile);
    }
    PathBuf::from("/")
}

/// Путь к profiles.toml: явный аргумент → XDG_CONFIG_HOME → ~/.config.
pub fn config_path(explicit: Option<PathBuf>) -> PathBuf {
    if let Some(path) = explicit {
        return path;
    }
    if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME") {
        return PathBuf::from(xdg).join("gamerig").join("profiles.toml");
    }
    home().join(".config").join("gamerig").join("profiles.toml")
}

pub fn read_text<P: AsRef<Path>>(path: P) -> Option<String> {
    std::fs::read_to_string(path).ok()
}

pub fn is_linux() -> bool {
    cfg!(target_os = "linux")
}

/// Тип графической сессии: `x11`, `wayland` или `unknown`.
pub fn session_type() -> String {
    if let Ok(value) = std::env::var("XDG_SESSION_TYPE") {
        let value = value.trim().to_lowercase();
        if !value.is_empty() {
            return value;
        }
    }
    if std::env::var_os("WAYLAND_DISPLAY").is_some() {
        return "wayland".to_string();
    }
    if std::env::var_os("DISPLAY").is_some() {
        return "x11".to_string();
    }
    "unknown".to_string()
}

/// Первая непустая строка вывода — для коротких сообщений об ошибках.
pub fn first_line(text: &str) -> &str {
    text.lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or("")
}
