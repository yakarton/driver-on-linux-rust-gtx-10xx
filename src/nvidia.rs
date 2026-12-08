use crate::sys;
use crate::PerfAction;
use anyhow::{bail, Result};

const SMI_FIELDS: &str = "name,driver_version,memory.total,memory.used,temperature.gpu,\
utilization.gpu,clocks.current.graphics,clocks.current.memory,power.draw,power.limit";

/// Версия драйвера из nvidia-smi, если он доступен.
pub fn driver_version() -> Option<String> {
    let out = sys::capture(
        "nvidia-smi",
        &[
            "--query-gpu=driver_version",
            "--format=csv,noheader,nounits",
        ],
    )?;
    if !out.success {
        return None;
    }
    out.stdout.lines().next().map(str::to_string)
}

pub fn print_gpu() -> Result<()> {
    if sys::which("nvidia-smi").is_none() {
        bail!(
            "nvidia-smi не найден.\n\
             Установите проприетарный драйвер: см. arch/install.sh \
             (пакеты nvidia-580xx-utils / nvidia-580xx-dkms)."
        );
    }

    let arg = format!("--query-gpu={SMI_FIELDS}");
    let out = sys::capture("nvidia-smi", &[&arg, "--format=csv,noheader,nounits"])
        .ok_or_else(|| anyhow::anyhow!("не удалось запустить nvidia-smi"))?;

    if !out.success {
        bail!(
            "nvidia-smi завершился с ошибкой:\n{}\n\
             Проверьте, что модуль nvidia загружен: lsmod | grep nvidia",
            out.combined()
        );
    }

    let line = out.stdout.lines().next().unwrap_or_default();
    let v: Vec<&str> = line.split(',').map(str::trim).collect();
    let get = |i: usize| v.get(i).copied().filter(|s| !s.is_empty()).unwrap_or("n/a");

    println!("GPU:            {}", get(0));
    println!("Драйвер:        {}", get(1));
    println!("VRAM:           {} / {} MiB", get(3), get(2));
    println!("Температура:    {} °C", get(4));
    println!("Загрузка GPU:   {} %", get(5));
    println!("Частота ядра:   {} MHz", get(6));
    println!("Частота памяти: {} MHz", get(7));
    println!("Потребление:    {} / {} W", get(8), get(9));

    if let Ok(major) = get(1).split('.').next().unwrap_or("").parse::<u32>() {
        if cfg!(target_os = "linux") && major > 580 {
            println!();
            println!(
                "Внимание: ветка {major}.xx не поддерживает Pascal (GTX 10xx). \
                 Нужен nvidia-580xx-dkms."
            );
        }
    }
    if get(2) != "n/a" {
        if let Ok(total) = get(2).parse::<u64>() {
            if total <= 2048 {
                println!();
                println!(
                    "2 GB VRAM: ставьте текстуры Low/Medium, включайте в игре FSR или XeSS \
                     (DLSS на Pascal не работает) и закрывайте браузер перед запуском."
                );
            } else if total <= 4096 {
                println!();
                println!("4 GB VRAM: текстуры Medium, тени Low, RT выключен (Pascal не умеет RT).");
            }
        }
    }
    Ok(())
}

pub fn perf(action: PerfAction) -> Result<()> {
    match action {
        PerfAction::Status => status(),
        PerfAction::On => set_mode(1),
        PerfAction::Off => set_mode(0),
    }
}

fn require_settings() -> Result<()> {
    if sys::which("nvidia-settings").is_none() {
        bail!("nvidia-settings не найден. Установите nvidia-580xx-utils.");
    }
    if std::env::var_os("DISPLAY").is_none() && std::env::var_os("WAYLAND_DISPLAY").is_none() {
        bail!(
            "нет DISPLAY/WAYLAND_DISPLAY — nvidia-settings работает только \
             внутри графической сессии."
        );
    }
    Ok(())
}

fn set_mode(mode: u32) -> Result<()> {
    require_settings()?;
    let assignment = format!("GPUPowerMizerMode={mode}");
    match sys::capture("nvidia-settings", &["-a", &assignment]) {
        Some(out) if out.success => {
            println!(
                "PowerMizer: {}",
                if mode == 1 {
                    "Prefer maximum performance (GPU не сбрасывает частоты)"
                } else {
                    "Auto / адаптивный режим"
                }
            );
            Ok(())
        }
        Some(out) => bail!("nvidia-settings вернул ошибку:\n{}", out.combined()),
        None => bail!("не удалось запустить nvidia-settings"),
    }
}

fn status() -> Result<()> {
    require_settings()?;
    let out = sys::capture("nvidia-settings", &["-q", "GPUPowerMizerMode"])
        .ok_or_else(|| anyhow::anyhow!("не удалось запустить nvidia-settings"))?;
    if !out.success {
        bail!("nvidia-settings вернул ошибку:\n{}", out.combined());
    }

    match parse_mode(&out.stdout) {
        Some(1) => println!("PowerMizer: 1 — Prefer maximum performance"),
        Some(0) => println!("PowerMizer: 0 — Auto / адаптивный"),
        Some(2) => println!("PowerMizer: 2 — Prefer consistent performance"),
        Some(other) => println!("PowerMizer: {other} (неизвестное значение)"),
        None => println!("PowerMizer: не удалось разобрать ответ:\n{}", out.stdout),
    }

    if let Some(version) = driver_version() {
        println!("Драйвер:    {version}");
    }
    Ok(())
}

fn parse_mode(text: &str) -> Option<u32> {
    for line in text.lines() {
        if !line.contains("GPUPowerMizerMode") {
            continue;
        }
        if let Some((_, rest)) = line.rsplit_once(':') {
            let token = rest
                .trim()
                .trim_end_matches('.')
                .split_whitespace()
                .next()
                .unwrap_or("");
            if let Ok(value) = token.parse() {
                return Some(value);
            }
        }
    }
    None
}
