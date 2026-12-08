use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};

use crate::color::ColorProfile;

pub const EXAMPLE: &str = include_str!("../examples/profiles.toml");

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub color: BTreeMap<String, ColorProfile>,
    pub profiles: BTreeMap<String, GameProfile>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct GameProfile {
    pub color: Option<String>,
    pub gamemode: bool,
    pub mangohud: bool,
    pub env: BTreeMap<String, String>,
}

impl Config {
    /// Встроенные профили: работают даже без файла конфигурации.
    pub fn builtin() -> Self {
        let mut color = BTreeMap::new();
        color.insert("windows".to_string(), ColorProfile::default());
        color.insert(
            "vivid".to_string(),
            ColorProfile {
                gamma: 0.95,
                contrast: 1.06,
                digital_vibrance: Some(200),
                ..ColorProfile::default()
            },
        );
        color.insert(
            "warm".to_string(),
            ColorProfile {
                temperature: 5000,
                ..ColorProfile::default()
            },
        );

        let mut profiles = BTreeMap::new();
        profiles.insert(
            "default".to_string(),
            GameProfile {
                color: Some("windows".to_string()),
                gamemode: true,
                ..GameProfile::default()
            },
        );
        profiles.insert(
            "competitive".to_string(),
            GameProfile {
                color: Some("vivid".to_string()),
                gamemode: true,
                mangohud: true,
                ..GameProfile::default()
            },
        );
        profiles.insert(
            "movie".to_string(),
            GameProfile {
                color: Some("warm".to_string()),
                ..GameProfile::default()
            },
        );

        Self { color, profiles }
    }

    pub fn parse(text: &str) -> Result<Self> {
        let parsed: Self = toml::from_str(text).context("некорректный TOML")?;
        for (name, profile) in &parsed.color {
            profile
                .validate()
                .with_context(|| format!("цветовой профиль '{name}'"))?;
        }
        Ok(parsed)
    }

    /// Прочитать конфиг и наложить его поверх встроенных профилей.
    pub fn load(path: &Path) -> Result<Self> {
        let mut config = Self::builtin();
        if !path.is_file() {
            return Ok(config);
        }
        let text = fs::read_to_string(path)
            .with_context(|| format!("не удалось прочитать {}", path.display()))?;
        let parsed =
            Self::parse(&text).with_context(|| format!("ошибка в файле {}", path.display()))?;
        config.color.extend(parsed.color);
        config.profiles.extend(parsed.profiles);
        Ok(config)
    }

    pub fn profile(&self, name: &str) -> Result<&GameProfile> {
        self.profiles.get(name).with_context(|| {
            format!(
                "профиль '{name}' не найден. Доступны: {}",
                self.profile_names().join(", ")
            )
        })
    }

    pub fn color_profile(&self, name: &str) -> Result<&ColorProfile> {
        self.color.get(name).with_context(|| {
            format!(
                "цветовой профиль '{name}' не найден. Доступны: {}",
                self.color_names().join(", ")
            )
        })
    }

    pub fn profile_names(&self) -> Vec<&str> {
        self.profiles.keys().map(String::as_str).collect()
    }

    pub fn color_names(&self) -> Vec<&str> {
        self.color.keys().map(String::as_str).collect()
    }

    /// Создать пример конфигурации.
    pub fn write_example(path: &Path, force: bool) -> Result<()> {
        if path.exists() && !force {
            bail!(
                "файл уже существует: {} (перезаписать: --force)",
                path.display()
            );
        }
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .with_context(|| format!("не удалось создать {}", parent.display()))?;
        }
        fs::write(path, EXAMPLE)
            .with_context(|| format!("не удалось записать {}", path.display()))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn example_config_parses() {
        let config = Config::parse(EXAMPLE).expect("пример должен быть валидным");
        assert!(config.profiles.contains_key("default"));
        assert!(config.profiles.contains_key("competitive"));
        assert!(config.color.contains_key("windows"));
    }

    #[test]
    fn builtin_profiles_exist() {
        let config = Config::builtin();
        assert!(config.profile("default").is_ok());
        assert!(config.color_profile("windows").is_ok());
        assert!(config.profile("nope").is_err());
    }
}
