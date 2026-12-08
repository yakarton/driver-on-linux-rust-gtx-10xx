use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::Result;

use crate::sys;

#[derive(Default)]
struct Report {
    warnings: usize,
    failures: usize,
}

impl Report {
    fn ok(&self, title: &str, detail: &str) {
        line(" OK ", title, detail);
    }

    fn info(&self, title: &str, detail: &str) {
        line("INFO", title, detail);
    }

    fn warn(&mut self, title: &str, detail: &str) {
        self.warnings += 1;
        line("WARN", title, detail);
    }

    fn fail(&mut self, title: &str, detail: &str) {
        self.failures += 1;
        line("FAIL", title, detail);
    }

    fn hint(&self, text: &str) {
        println!("       -> {text}");
    }
}

fn line(tag: &str, title: &str, detail: &str) {
    if detail.is_empty() {
        println!("[{tag}] {title}");
    } else {
        println!("[{tag}] {title}: {detail}");
    }
}

fn section(title: &str) {
    println!("\n== {title} ==");
}

pub fn run() -> Result<()> {
    println!("gamerig doctor: проверка окружения для игр на NVIDIA + Arch Linux");

    let mut report = Report::default();

    section("Система");
    if !sys::is_linux() {
        report.warn("ОС", "не Linux — проверки рассчитаны на Arch Linux");
        println!("\nИтог: запустите gamerig doctor на целевой машине.");
        return Ok(());
    }

    let os = os_release();
    let pretty = os
        .get("PRETTY_NAME")
        .cloned()
        .unwrap_or_else(|| "Linux".to_string());
    let is_arch = os.get("ID").map(String::as_str) == Some("arch")
        || os
            .get("ID_LIKE")
            .map(|value| value.split_whitespace().any(|word| word == "arch"))
            .unwrap_or(false);
    if is_arch {
        report.ok("ОС", &pretty);
    } else {
        report.warn("ОС", &pretty);
        report.hint("инструкции и пакеты рассчитаны на Arch Linux");
    }

    if let Some(out) = sys::capture("uname", &["-r"]) {
        report.ok("Ядро", out.stdout.trim());
    }

    let session = sys::session_type();
    match session.as_str() {
        "x11" => report.ok("Сессия", "X11"),
        "wayland" => {
            report.warn("Сессия", "Wayland");
            report.hint(
                "гамма и Digital Vibrance через gamerig действуют только на XWayland; \
                 в Wayland цветом управляет композитор",
            );
        }
        _ => {
            report.warn("Сессия", "не определена (нет DISPLAY/WAYLAND_DISPLAY)");
            report.hint("цвет можно менять только из графической сессии");
        }
    }

    section("GPU и драйвер");
    let lspci = sys::capture("lspci", &["-nn"])
        .map(|out| out.stdout)
        .unwrap_or_default();
    let gpus: Vec<String> = lspci
        .lines()
        .filter(|line| {
            let lower = line.to_lowercase();
            (lower.contains("nvidia") || lower.contains("[10de:"))
                && (lower.contains("vga")
                    || lower.contains("3d controller")
                    || lower.contains("display controller"))
        })
        .map(|line| {
            line.split_once(": ")
                .map(|(_, rest)| rest.trim().to_string())
                .unwrap_or_else(|| line.trim().to_string())
        })
        .collect();

    if gpus.is_empty() {
        report.fail("NVIDIA GPU", "не найдена в lspci");
        report.hint("проверьте, что карта не отключена в BIOS/UEFI, и установлен пакет pciutils");
    } else {
        for gpu in &gpus {
            report.ok("NVIDIA GPU", gpu);
        }
    }

    let smi = sys::capture(
        "nvidia-smi",
        &[
            "--query-gpu=name,driver_version,memory.total",
            "--format=csv,noheader",
        ],
    );
    match &smi {
        Some(out) if out.success => {
            let first = out.stdout.lines().next().unwrap_or("").trim();
            report.ok("nvidia-smi", first);
            let version = first
                .split(',')
                .nth(1)
                .map(|value| value.trim().to_string())
                .unwrap_or_default();
            let major = version
                .split('.')
                .next()
                .and_then(|value| value.parse::<u32>().ok());
            let legacy = gpus.iter().any(|gpu| needs_legacy_driver(gpu));
            match major {
                Some(major) if major > 580 && legacy => {
                    report.fail(
                        "Ветка драйвера",
                        &format!("{version} не поддерживает Pascal"),
                    );
                    report.hint(
                        "установите nvidia-580xx-dkms / nvidia-580xx-utils из AUR (arch/install.sh)",
                    );
                }
                Some(major) if major < 580 && legacy => {
                    report.warn(
                        "Ветка драйвера",
                        &format!("{version} (для Pascal актуальна ветка 580xx)"),
                    );
                }
                _ => report.ok("Ветка драйвера", &version),
            }
        }
        Some(out) => {
            report.fail("nvidia-smi", sys::first_line(&out.combined()));
            report.hint("драйвер не работает: смотрите dmesg | grep -i nvidia");
        }
        None => {
            report.fail("nvidia-smi", "не найден");
            report.hint("установите драйвер: sudo ./arch/install.sh");
        }
    }

    if let Some(text) = sys::read_text("/proc/driver/nvidia/version") {
        let line = text.lines().next().unwrap_or("").trim();
        if !line.is_empty() {
            report.info("Модуль ядра", line);
        }
    }

    for parameter in ["modeset", "fbdev"] {
        let path = format!("/sys/module/nvidia_drm/parameters/{parameter}");
        let title = format!("nvidia_drm.{parameter}");
        match sys::read_text(&path) {
            Some(value) if value.trim() == "Y" => report.ok(&title, "включён"),
            Some(value) => {
                report.warn(&title, value.trim());
                report.hint("добавьте options nvidia_drm modeset=1 fbdev=1 в /etc/modprobe.d/");
            }
            None => report.warn(&title, "параметр не найден"),
        }
    }

    section("Vulkan");
    match sys::capture("vulkaninfo", &["--summary"]) {
        Some(out) if out.success => {
            let mut detail = summary_value(&out.stdout, "deviceName")
                .unwrap_or_else(|| "устройство не найдено".to_string());
            if let Some(driver) = summary_value(&out.stdout, "driverName")
                .or_else(|| summary_value(&out.stdout, "driverInfo"))
            {
                detail = format!("{detail} / {driver}");
            }
            report.ok("vulkaninfo", &detail);
            if !out.stdout.to_lowercase().contains("nvidia") {
                report.warn("Vulkan ICD", "NVIDIA Vulkan-драйвер не обнаружен");
                report.hint("проверьте пакеты nvidia-580xx-utils, vulkan-icd-loader, lib32-vulkan-icd-loader");
            }
        }
        Some(out) => {
            report.fail("vulkaninfo", sys::first_line(&out.combined()));
            report.hint("чаще всего помогает перезагрузка после установки драйвера");
        }
        None => {
            report.warn("vulkaninfo", "не найден");
            report.hint("sudo pacman -S vulkan-tools");
        }
    }

    section("32-битные библиотеки (Steam / Proton)");
    let lib32 = Path::new("/usr/lib32");
    let needed = ["libGLX_nvidia.so", "libvulkan.so", "libnvidia-glcore.so"];
    let missing: Vec<&str> = needed
        .iter()
        .copied()
        .filter(|prefix| !has_prefix(lib32, prefix))
        .collect();
    if missing.is_empty() {
        report.ok("multilib", "библиотеки NVIDIA x86_64 + i686 на месте");
    } else {
        report.warn(
            "32-битные библиотеки",
            &format!("не найдены: {}", missing.join(", ")),
        );
        report.hint(
            "включите [multilib] в /etc/pacman.conf и установите \
             lib32-nvidia-580xx-utils lib32-vulkan-icd-loader",
        );
    }
    if multilib_enabled() {
        report.ok("multilib", "включён в /etc/pacman.conf");
    } else {
        report.warn("multilib", "не включён в /etc/pacman.conf");
        report.hint("раскомментируйте [multilib] и выполните sudo pacman -Sy");
    }

    section("Steam / Proton");
    let mut protons = Vec::new();
    for root in steam_common_dirs() {
        if let Ok(entries) = fs::read_dir(&root) {
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().to_string();
                if name.to_lowercase().starts_with("proton") {
                    protons.push(name);
                }
            }
        }
    }
    protons.sort();
    protons.dedup();
    if protons.is_empty() {
        report.warn("Proton", "не найден в библиотеках Steam");
        report.hint("Steam -> Настройки -> Совместимость -> включить Steam Play для всех игр");
    } else {
        report.ok("Proton", &protons.join(", "));
    }

    let mut custom = Vec::new();
    for dir in custom_proton_dirs() {
        if let Ok(entries) = fs::read_dir(&dir) {
            for entry in entries.flatten() {
                custom.push(entry.file_name().to_string_lossy().to_string());
            }
        }
    }
    custom.sort();
    custom.dedup();
    if !custom.is_empty() {
        report.ok("Proton-GE / кастомные", &custom.join(", "));
    }

    section("Инструменты");
    for (binary, note) in [
        ("gamemoderun", "gamemode: приоритет CPU/GPU в играх"),
        ("mangohud", "оверлей FPS/загрузки GPU"),
        ("gamescope", "мини-композитор для игр (опционально)"),
        ("steam", "клиент Steam"),
        ("wine", "Wine / Proton (опционально)"),
        ("nvidia-settings", "цвет и Digital Vibrance"),
    ] {
        match sys::which(binary) {
            Some(path) => report.ok(binary, &path.display().to_string()),
            None => {
                report.warn(binary, "не найден");
                report.hint(note);
            }
        }
    }

    println!();
    if report.failures > 0 {
        println!(
            "Итог: критичных проблем: {}. Исправьте пункты [FAIL] и запустите проверку снова.",
            report.failures
        );
    } else if report.warnings > 0 {
        println!(
            "Итог: критичных проблем нет, предупреждений: {}.",
            report.warnings
        );
    } else {
        println!("Итог: всё в порядке.");
    }
    Ok(())
}

fn os_release() -> BTreeMap<String, String> {
    let mut result = BTreeMap::new();
    if let Some(text) = sys::read_text("/etc/os-release") {
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some((key, value)) = line.split_once('=') {
                result.insert(key.to_string(), value.trim().trim_matches('"').to_string());
            }
        }
    }
    result
}

fn summary_value(text: &str, key: &str) -> Option<String> {
    text.lines().find_map(|line| {
        let (name, value) = line.split_once('=')?;
        if name.trim() == key {
            Some(value.trim().to_string())
        } else {
            None
        }
    })
}

fn has_prefix(dir: &Path, prefix: &str) -> bool {
    fs::read_dir(dir)
        .map(|entries| {
            entries
                .flatten()
                .any(|entry| entry.file_name().to_string_lossy().starts_with(prefix))
        })
        .unwrap_or(false)
}

fn multilib_enabled() -> bool {
    sys::read_text("/etc/pacman.conf")
        .map(|text| text.lines().any(|line| line.trim() == "[multilib]"))
        .unwrap_or(false)
}

fn steam_common_dirs() -> Vec<PathBuf> {
    let home = sys::home();
    [
        home.join(".steam/steam/steamapps/common"),
        home.join(".local/share/Steam/steamapps/common"),
        home.join(".var/app/com.valvesoftware.Steam/.local/share/Steam/steamapps/common"),
    ]
    .into_iter()
    .filter(|path| path.is_dir())
    .collect()
}

fn custom_proton_dirs() -> Vec<PathBuf> {
    let home = sys::home();
    [
        home.join(".steam/steam/compatibilitytools.d"),
        home.join(".local/share/Steam/compatibilitytools.d"),
    ]
    .into_iter()
    .filter(|path| path.is_dir())
    .collect()
}

/// Карты, для которых актуальна ветка 580xx (Pascal, Maxwell, Volta и старше).
fn needs_legacy_driver(gpu: &str) -> bool {
    let gpu = gpu.to_uppercase();
    const NEWER: [&str; 7] = [
        "RTX",
        "GTX 16",
        "TITAN RTX",
        "QUADRO RTX",
        "QUADRO T",
        "TESLA T4",
        "GTX 1650",
    ];
    if NEWER.iter().any(|marker| gpu.contains(marker)) {
        return false;
    }
    const LEGACY: [&str; 16] = [
        "GTX 10", "GT 10", "GTX 9", "GT 9", "GTX 745", "MX1", "MX2", "MX3", "QUADRO P", "QUADRO M",
        "QUADRO K", "TESLA P", "TESLA M", "TESLA V", "TITAN X", "TITAN V",
    ];
    LEGACY.iter().any(|marker| gpu.contains(marker))
}
