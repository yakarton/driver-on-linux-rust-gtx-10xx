use std::ffi::OsString;
use std::process::Command;

use anyhow::{bail, Context, Result};

use crate::profile::GameProfile;
use crate::sys;

/// Обёртки (gamemoderun, mangohud), которые реально установлены.
pub fn wrappers(profile: &GameProfile) -> Vec<String> {
    let mut result = Vec::new();
    if profile.gamemode {
        if sys::which("gamemoderun").is_some() {
            result.push("gamemoderun".to_string());
        } else {
            eprintln!("внимание: gamemoderun не найден, режим gamemode пропущен");
        }
    }
    if profile.mangohud {
        if sys::which("mangohud").is_some() {
            result.push("mangohud".to_string());
        } else {
            eprintln!("внимание: mangohud не найден, оверлей пропущен");
        }
    }
    result
}

/// Запустить команду с окружением профиля и вернуть её код возврата.
pub fn run(profile: &GameProfile, argv: &[String]) -> Result<i32> {
    let Some((program, args)) = argv.split_first() else {
        bail!("не указана команда: gamerig run <профиль> -- <команда> [аргументы]");
    };

    let mut parts: Vec<OsString> = wrappers(profile).into_iter().map(OsString::from).collect();
    parts.push(OsString::from(program));
    parts.extend(args.iter().map(OsString::from));

    let mut command = Command::new(&parts[0]);
    command.args(&parts[1..]);
    for (key, value) in &profile.env {
        command.env(key, value);
    }

    println!("$ {}", render(&parts));
    let status = command
        .status()
        .with_context(|| format!("не удалось запустить {program}"))?;
    Ok(status.code().unwrap_or(1))
}

/// Строка для Steam → Свойства → Параметры запуска.
pub fn steam_line(profile: &GameProfile) -> String {
    let mut pieces = Vec::new();
    for (key, value) in &profile.env {
        pieces.push(format!("{key}={}", quote(value)));
    }
    pieces.extend(wrappers(profile));
    pieces.push("%command%".to_string());
    pieces.join(" ")
}

pub fn describe(name: &str, profile: &GameProfile) {
    let mut features = Vec::new();
    if profile.gamemode {
        features.push("gamemode".to_string());
    }
    if profile.mangohud {
        features.push("mangohud".to_string());
    }
    if let Some(color) = &profile.color {
        features.push(format!("цвет: {color}"));
    }
    let features = if features.is_empty() {
        "без обёрток и без смены цвета".to_string()
    } else {
        features.join(", ")
    };
    println!("Профиль '{name}': {features}");
}

fn render(parts: &[OsString]) -> String {
    parts
        .iter()
        .map(|part| quote(&part.to_string_lossy()))
        .collect::<Vec<_>>()
        .join(" ")
}

fn quote(value: &str) -> String {
    let safe = !value.is_empty()
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_./:=+,".contains(c));
    if safe {
        value.to_string()
    } else {
        format!("'{}'", value.replace('\'', "'\\''"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quotes_spaces() {
        assert_eq!(quote("fps,gpuload"), "fps,gpuload");
        assert_eq!(quote("hello world"), "'hello world'");
        assert_eq!(quote("it's"), "'it'\\''s'");
    }

    #[test]
    fn steam_line_ends_with_command() {
        let profile = GameProfile {
            gamemode: false,
            ..GameProfile::default()
        };
        assert_eq!(steam_line(&profile), "%command%");
    }
}
