use std::collections::HashSet;

use anyhow::{bail, ensure, Context, Result};
use serde::{Deserialize, Serialize};

use crate::sys;

pub const MIN_TEMPERATURE: u32 = 3400;
pub const MAX_TEMPERATURE: u32 = 9000;

/// Описание цветового профиля. Значения по умолчанию нейтральны:
/// именно так выглядит рабочий стол Windows с настройками NVIDIA по умолчанию.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ColorProfile {
    /// 1.0 — без изменений, > 1 — светлее середину, < 1 — темнее.
    pub gamma: f32,
    /// 1.0 — без изменений, > 1 — контрастнее.
    pub contrast: f32,
    /// Сдвиг яркости в процентах, -50..50.
    pub brightness: f32,
    /// Цветовая температура белой точки, 3400..9000 K (6500 — нейтрально).
    pub temperature: u32,
    /// Digital Vibrance: -1024..1023 (0 — как в Windows по умолчанию, 1023 — максимум).
    pub digital_vibrance: Option<i32>,
}

impl Default for ColorProfile {
    fn default() -> Self {
        Self {
            gamma: 1.0,
            contrast: 1.0,
            brightness: 0.0,
            temperature: 6500,
            digital_vibrance: None,
        }
    }
}

impl ColorProfile {
    pub fn validate(&self) -> Result<()> {
        ensure!(
            self.gamma.is_finite() && (0.5..=2.5).contains(&self.gamma),
            "gamma должна быть в диапазоне 0.5..2.5 (сейчас {})",
            self.gamma
        );
        ensure!(
            self.contrast.is_finite() && (0.5..=1.5).contains(&self.contrast),
            "contrast должен быть в диапазоне 0.5..1.5 (сейчас {})",
            self.contrast
        );
        ensure!(
            self.brightness.is_finite() && (-50.0..=50.0).contains(&self.brightness),
            "brightness должна быть в диапазоне -50..50 (сейчас {})",
            self.brightness
        );
        ensure!(
            (MIN_TEMPERATURE..=MAX_TEMPERATURE).contains(&self.temperature),
            "temperature должна быть в диапазоне {MIN_TEMPERATURE}..{MAX_TEMPERATURE} K (сейчас {})",
            self.temperature
        );
        if let Some(value) = self.digital_vibrance {
            ensure!(
                (-1024..=1023).contains(&value),
                "digital_vibrance должен быть в диапазоне -1024..1023 (сейчас {value})"
            );
        }
        Ok(())
    }

    pub fn summary(&self) -> String {
        let mut parts = vec![
            format!("гамма {:.2}", self.gamma),
            format!("контраст {:.2}", self.contrast),
            format!("яркость {:+.0}%", self.brightness),
            format!("{}K", self.temperature),
        ];
        if let Some(value) = self.digital_vibrance {
            parts.push(format!("vibrance {value:+}"));
        }
        parts.join(", ")
    }
}

/// Применённая гамма: имя выхода и размер аппаратной LUT.
pub struct Applied {
    pub name: String,
    pub gamma_size: usize,
}

/// Построить таблицу гаммы (R, G, B) заданного размера.
pub fn build_ramp(profile: &ColorProfile, size: usize) -> (Vec<u16>, Vec<u16>, Vec<u16>) {
    let size = size.max(2);
    let (wr, wg, wb) = kelvin_weights(profile.temperature);
    let mut red = Vec::with_capacity(size);
    let mut green = Vec::with_capacity(size);
    let mut blue = Vec::with_capacity(size);

    let denom = (size - 1) as f32;
    for i in 0..size {
        let x = i as f32 / denom;
        let mut value = (x - 0.5) * profile.contrast + 0.5 + profile.brightness / 100.0;
        value = value.clamp(0.0, 1.0).powf(1.0 / profile.gamma);
        red.push(to_u16(value * wr));
        green.push(to_u16(value * wg));
        blue.push(to_u16(value * wb));
    }

    (red, green, blue)
}

fn to_u16(value: f32) -> u16 {
    (value.clamp(0.0, 1.0) * 65535.0).round() as u16
}

/// Множители каналов для цветовой температуры, нормированные на 6500 K.
fn kelvin_weights(kelvin: u32) -> (f32, f32, f32) {
    let (r0, g0, b0) = linear_srgb(6500.0);
    let (r, g, b) = linear_srgb(kelvin as f32);
    let ratio = |value: f32, base: f32| {
        if base.abs() > 1e-6 {
            (value / base).clamp(0.0, 4.0)
        } else {
            1.0
        }
    };
    let (r, g, b) = (ratio(r, r0), ratio(g, g0), ratio(b, b0));
    let max = r.max(g).max(b).max(1.0);
    (r / max, g / max, b / max)
}

/// Приближение Планковского локуса (Kim et al.) → xy.
// Коэффициенты взяты из статьи и намеренно оставлены с полной точностью.
#[allow(clippy::excessive_precision)]
fn cct_xy(kelvin: f32) -> (f32, f32) {
    let t = kelvin;
    let x = if t <= 4000.0 {
        -0.2661239e9 / t.powi(3) - 0.2343589e6 / t.powi(2) + 0.8776956e3 / t + 0.179910
    } else {
        -3.0258469e9 / t.powi(3) + 2.1070379e6 / t.powi(2) + 0.2226347e3 / t + 0.240390
    };
    let y = if t <= 2222.0 {
        -1.1063814 * x.powi(3) - 1.34811020 * x.powi(2) + 2.18555832 * x - 0.20219683
    } else if t <= 4000.0 {
        -0.9549476 * x.powi(3) - 1.37418593 * x.powi(2) + 2.09137015 * x - 0.16748867
    } else {
        3.0817580 * x.powi(3) - 5.87338670 * x.powi(2) + 3.75112997 * x - 0.37001483
    };
    (x, y)
}

fn linear_srgb(kelvin: f32) -> (f32, f32, f32) {
    let (x, y) = cct_xy(kelvin);
    if y.abs() < 1e-6 {
        return (1.0, 1.0, 1.0);
    }
    let big_x = x / y;
    let big_z = (1.0 - x - y) / y;
    (
        3.2406 * big_x - 1.5372 - 0.4986 * big_z,
        -0.9689 * big_x + 1.8758 + 0.0415 * big_z,
        0.0557 * big_x - 0.2040 + 1.0570 * big_z,
    )
}

/// Применить гамму ко всем активным выходам X11.
pub fn apply_gamma(profile: &ColorProfile) -> Result<Vec<Applied>> {
    use x11rb::connection::Connection as X11Connection;
    use x11rb::protocol::randr::{self, ConnectionExt as RandrExt};

    profile.validate()?;

    let (conn, screen_num) = x11rb::connect(None).context(
        "не удалось подключиться к X11 (переменная DISPLAY). Управление гаммой возможно только в X11/XWayland",
    )?;
    let root = conn.setup().roots[screen_num].root;
    let resources = conn
        .randr_get_screen_resources(root)?
        .reply()
        .context("XRandR: не удалось получить ресурсы экрана")?;

    let mut applied = Vec::new();
    let mut seen = HashSet::new();

    for output in &resources.outputs {
        let info = conn
            .randr_get_output_info(*output, resources.config_timestamp)?
            .reply()?;
        if info.connection != randr::Connection::CONNECTED || info.crtc == x11rb::NONE {
            continue;
        }
        if !seen.insert(info.crtc) {
            continue;
        }
        let size = conn.randr_get_crtc_gamma_size(info.crtc)?.reply()?.size as usize;
        if size < 2 {
            continue;
        }
        let (red, green, blue) = build_ramp(profile, size);
        conn.randr_set_crtc_gamma(info.crtc, &red, &green, &blue)?
            .check()
            .with_context(|| format!("XRandR: не удалось задать гамму для CRTC {}", info.crtc))?;
        applied.push(Applied {
            name: String::from_utf8_lossy(&info.name).into_owned(),
            gamma_size: size,
        });
    }

    if applied.is_empty() {
        bail!("не найдено ни одного активного выхода X11 — гамма не применена");
    }
    Ok(applied)
}

/// Имена подключённых выходов (нужны для Digital Vibrance).
pub fn connected_outputs() -> Result<Vec<String>> {
    use x11rb::connection::Connection as X11Connection;
    use x11rb::protocol::randr::{self, ConnectionExt as RandrExt};

    let (conn, screen_num) = x11rb::connect(None).context("не удалось подключиться к X11")?;
    let root = conn.setup().roots[screen_num].root;
    let resources = conn.randr_get_screen_resources(root)?.reply()?;
    let mut names = Vec::new();
    for output in &resources.outputs {
        let info = conn
            .randr_get_output_info(*output, resources.config_timestamp)?
            .reply()?;
        if info.connection == randr::Connection::CONNECTED && info.crtc != x11rb::NONE {
            names.push(String::from_utf8_lossy(&info.name).into_owned());
        }
    }
    Ok(names)
}

/// Задать Digital Vibrance через nvidia-settings. Возвращает список выходов.
pub fn set_vibrance(value: i32, outputs: &[String]) -> Result<Vec<String>> {
    ensure!(
        (-1024..=1023).contains(&value),
        "Digital Vibrance должен быть в диапазоне -1024..1023"
    );
    let settings = sys::which("nvidia-settings").context(
        "nvidia-settings не найден (установите nvidia-580xx-settings или nvidia-settings)",
    )?;

    let mut applied = Vec::new();
    let mut errors = Vec::new();

    for display in outputs {
        // Два варианта синтаксиса: разные версии драйвера понимают разные цели.
        let attempts = [
            format!("[dpy:{display}]/DigitalVibrance={value}"),
            format!("[gpu:0]/DigitalVibrance[{display}]={value}"),
        ];
        let mut success = false;
        for expression in &attempts {
            match sys::capture(&settings, &["-a", expression.as_str()]) {
                Some(out) if out.success => {
                    success = true;
                    break;
                }
                Some(out) => {
                    let message = sys::first_line(&out.combined()).to_string();
                    if !message.is_empty() {
                        errors.push(format!("{display}: {message}"));
                    }
                }
                None => break,
            }
        }
        if success {
            applied.push(display.clone());
        }
    }

    if applied.is_empty() {
        bail!(
            "nvidia-settings не смог задать Digital Vibrance{}",
            if errors.is_empty() {
                String::new()
            } else {
                format!(": {}", errors.join("; "))
            }
        );
    }
    Ok(applied)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_profile_is_identity() {
        let (red, green, blue) = build_ramp(&ColorProfile::default(), 256);
        for i in 0..256 {
            let expected = (i as f32 / 255.0 * 65535.0).round() as i32;
            assert!((red[i] as i32 - expected).abs() <= 2);
            assert!((green[i] as i32 - expected).abs() <= 2);
            assert!((blue[i] as i32 - expected).abs() <= 2);
        }
    }

    #[test]
    fn warm_temperature_reduces_blue() {
        let (r, g, b) = kelvin_weights(4000);
        assert!(r > g && g > b, "ожидалось r > g > b, получено {r} {g} {b}");
        assert!((r - 1.0).abs() < 0.01);
    }

    #[test]
    fn cool_temperature_reduces_red() {
        let (r, g, b) = kelvin_weights(9000);
        assert!(b > g && g > r, "ожидалось b > g > r, получено {r} {g} {b}");
        assert!((b - 1.0).abs() < 0.01);
    }

    #[test]
    fn validation_rejects_bad_values() {
        let mut profile = ColorProfile::default();
        profile.gamma = 10.0;
        assert!(profile.validate().is_err());
        profile = ColorProfile::default();
        profile.digital_vibrance = Some(5000);
        assert!(profile.validate().is_err());
    }
}
