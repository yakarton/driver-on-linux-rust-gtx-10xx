mod color;
mod doctor;
mod launch;
mod nvidia;
mod profile;
mod sys;

use std::path::{Path, PathBuf};
use std::process::exit;

use anyhow::Result;
use clap::{Parser, Subcommand};

use crate::color::ColorProfile;
use crate::profile::Config;

#[derive(Parser)]
#[command(
    name = "gamerig",
    version,
    about = "Игровые профили и цветокоррекция для NVIDIA (GTX 10xx) на Arch Linux"
)]
struct Cli {
    /// Путь к profiles.toml (по умолчанию ~/.config/gamerig/profiles.toml)
    #[arg(long, global = true, value_name = "FILE")]
    config: Option<PathBuf>,

    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Проверить драйвер, Vulkan, Proton и инструменты
    Doctor,
    /// Показать GPU, драйвер, VRAM, температуру и частоты
    Gpu,
    /// Управление PowerMizer: максимум производительности или авто
    Perf {
        #[command(subcommand)]
        action: PerfAction,
    },
    /// Гамма, контраст, температура и Digital Vibrance
    Color {
        #[command(subcommand)]
        action: ColorAction,
    },
    /// Профили запуска игр
    Profile {
        #[command(subcommand)]
        action: ProfileAction,
    },
    /// Запустить программу с окружением профиля
    Run {
        /// Имя профиля (gamerig profile list)
        profile: String,
        /// Команда и аргументы
        #[arg(
            trailing_var_arg = true,
            allow_hyphen_values = true,
            required = true,
            value_name = "COMMAND"
        )]
        command: Vec<String>,
    },
    /// Вывести строку Launch Options для Steam
    Steam {
        /// Имя профиля
        profile: String,
    },
}

#[derive(Subcommand)]
enum ColorAction {
    /// Применить цветовой профиль
    Apply {
        /// Имя профиля из секции [color] (по умолчанию windows)
        name: Option<String>,
        /// Переопределить гамму (0.5..2.5)
        #[arg(long, value_name = "FLOAT")]
        gamma: Option<f32>,
        /// Переопределить контраст (0.5..1.5)
        #[arg(long, value_name = "FLOAT")]
        contrast: Option<f32>,
        /// Переопределить яркость (-50..50)
        #[arg(long, value_name = "PERCENT")]
        brightness: Option<f32>,
        /// Переопределить температуру (3400..9000 K)
        #[arg(long, value_name = "KELVIN")]
        temperature: Option<u32>,
        /// Переопределить Digital Vibrance (-1024..1023)
        #[arg(long, value_name = "VALUE")]
        vibrance: Option<i32>,
        /// Не менять Digital Vibrance
        #[arg(long)]
        no_vibrance: bool,
    },
    /// Вернуть нейтральную гамму и Digital Vibrance = 0
    Reset,
    /// Показать доступные цветовые профили
    List,
}

#[derive(Subcommand, Clone, Copy)]
enum PerfAction {
    /// Показать текущий режим PowerMizer
    Status,
    /// Prefer maximum performance — GPU не сбрасывает частоты
    On,
    /// Auto / адаптивный режим
    Off,
}

#[derive(Subcommand)]
enum ProfileAction {
    /// Список профилей запуска
    List,
    /// Показать профиль в формате TOML
    Show {
        /// Имя профиля
        name: String,
    },
    /// Создать файл конфигурации с примером
    Init {
        /// Перезаписать существующий файл
        #[arg(long)]
        force: bool,
    },
    /// Показать путь к файлу конфигурации
    Path,
}

fn main() {
    let cli = Cli::parse();
    match run(cli) {
        Ok(code) if code != 0 => exit(code),
        Ok(_) => {}
        Err(err) => {
            eprintln!("gamerig: {err:#}");
            exit(1);
        }
    }
}

fn run(cli: Cli) -> Result<i32> {
    let Cli {
        config: config_arg,
        command,
    } = cli;
    let path = sys::config_path(config_arg);

    match command {
        Command::Doctor => {
            doctor::run()?;
            Ok(0)
        }
        Command::Gpu => {
            nvidia::print_gpu()?;
            Ok(0)
        }
        Command::Perf { action } => {
            nvidia::perf(action)?;
            Ok(0)
        }
        Command::Color { action } => {
            let config = Config::load(&path)?;
            run_color(&config, action)
        }
        Command::Profile { action } => run_profile(&path, action),
        Command::Run { profile, command } => {
            let config = Config::load(&path)?;
            let selected = config.profile(&profile)?;
            launch::describe(&profile, selected);
            if let Some(color_name) = &selected.color {
                match config.color_profile(color_name) {
                    Ok(color_profile) => {
                        println!("Цвет: {color_name} ({})", color_profile.summary());
                        apply_color(color_profile, false)?;
                    }
                    Err(err) => eprintln!("внимание: {err:#}"),
                }
            }
            launch::run(selected, &command)
        }
        Command::Steam { profile } => {
            let config = Config::load(&path)?;
            let selected = config.profile(&profile)?;
            println!("{}", launch::steam_line(selected));
            Ok(0)
        }
    }
}

fn run_color(config: &Config, action: ColorAction) -> Result<i32> {
    match action {
        ColorAction::List => {
            println!(
                "{:<14}{:<8}{:<10}{:<10}{:<8}vibrance",
                "name", "gamma", "contrast", "bright", "temp"
            );
            for (name, color_profile) in &config.color {
                let vibrance = color_profile
                    .digital_vibrance
                    .map(|value| value.to_string())
                    .unwrap_or_else(|| "-".to_string());
                println!(
                    "{:<14}{:<8.2}{:<10.2}{:<+10.0}{:<8}{}",
                    name,
                    color_profile.gamma,
                    color_profile.contrast,
                    color_profile.brightness,
                    format!("{}K", color_profile.temperature),
                    vibrance
                );
            }
            Ok(0)
        }
        ColorAction::Apply {
            name,
            gamma,
            contrast,
            brightness,
            temperature,
            vibrance,
            no_vibrance,
        } => {
            let key = name.unwrap_or_else(|| "windows".to_string());
            let mut color_profile = *config.color_profile(&key)?;
            if let Some(value) = gamma {
                color_profile.gamma = value;
            }
            if let Some(value) = contrast {
                color_profile.contrast = value;
            }
            if let Some(value) = brightness {
                color_profile.brightness = value;
            }
            if let Some(value) = temperature {
                color_profile.temperature = value;
            }
            if no_vibrance {
                color_profile.digital_vibrance = None;
            }
            if let Some(value) = vibrance {
                color_profile.digital_vibrance = Some(value);
            }
            color_profile.validate()?;
            println!("Цветовой профиль '{key}': {}", color_profile.summary());
            if !apply_color(&color_profile, no_vibrance)? {
                anyhow::bail!("гамма не применена (см. сообщение выше)");
            }
            Ok(0)
        }
        ColorAction::Reset => {
            let color_profile = ColorProfile {
                digital_vibrance: Some(0),
                ..ColorProfile::default()
            };
            println!("Сброс цвета: {}", color_profile.summary());
            if !apply_color(&color_profile, false)? {
                anyhow::bail!("гамма не применена (см. сообщение выше)");
            }
            Ok(0)
        }
    }
}

/// Применить гамму, а затем (если задано) Digital Vibrance.
/// Возвращает `true`, если гамма действительно применена.
fn apply_color(color_profile: &ColorProfile, skip_vibrance: bool) -> Result<bool> {
    if sys::session_type() == "wayland" {
        eprintln!(
            "внимание: Wayland — гамма подействует только на окна XWayland; \
             глобальную гамму задаёт композитор"
        );
    }

    let (outputs, gamma_ok) = match color::apply_gamma(color_profile) {
        Ok(applied) => {
            let summary = applied
                .iter()
                .map(|output| format!("{} (LUT {})", output.name, output.gamma_size))
                .collect::<Vec<_>>()
                .join(", ");
            println!("Гамма применена: {summary}");
            (
                applied
                    .into_iter()
                    .map(|output| output.name)
                    .collect::<Vec<_>>(),
                true,
            )
        }
        Err(err) => {
            eprintln!("гамма не применена: {err:#}");
            (color::connected_outputs().unwrap_or_default(), false)
        }
    };

    if skip_vibrance {
        return Ok(gamma_ok);
    }
    let Some(value) = color_profile.digital_vibrance else {
        return Ok(gamma_ok);
    };
    if outputs.is_empty() {
        eprintln!("насыщенность не применена: нет активных выходов X11");
        return Ok(gamma_ok);
    }
    match color::set_vibrance(value, &outputs) {
        Ok(applied) => println!("Digital Vibrance {value:+}: {}", applied.join(", ")),
        Err(err) => eprintln!("насыщенность не применена: {err:#}"),
    }
    Ok(gamma_ok)
}

fn run_profile(path: &Path, action: ProfileAction) -> Result<i32> {
    match action {
        ProfileAction::Path => {
            println!("{}", path.display());
            Ok(0)
        }
        ProfileAction::Init { force } => {
            Config::write_example(path, force)?;
            println!("Создан {}", path.display());
            Ok(0)
        }
        ProfileAction::List => {
            let config = Config::load(path)?;
            if !path.is_file() {
                println!(
                    "Файл {} не найден — показаны встроенные профили.",
                    path.display()
                );
                println!("Создать свой: gamerig profile init\n");
            }
            println!(
                "{:<14}{:<10}{:<10}{:<10}env",
                "name", "color", "gamemode", "mangohud"
            );
            for (name, game_profile) in &config.profiles {
                println!(
                    "{:<14}{:<10}{:<10}{:<10}{}",
                    name,
                    game_profile.color.as_deref().unwrap_or("-"),
                    yes_no(game_profile.gamemode),
                    yes_no(game_profile.mangohud),
                    game_profile.env.len()
                );
            }
            Ok(0)
        }
        ProfileAction::Show { name } => {
            let config = Config::load(path)?;
            let game_profile = config.profile(&name)?;
            println!("[profiles.{name}]");
            if let Some(color_name) = &game_profile.color {
                println!("color = \"{}\"", escape(color_name));
            }
            println!("gamemode = {}", game_profile.gamemode);
            println!("mangohud = {}", game_profile.mangohud);
            if !game_profile.env.is_empty() {
                println!("\n[profiles.{name}.env]");
                for (key, value) in &game_profile.env {
                    println!("{} = \"{}\"", escape(key), escape(value));
                }
            }
            Ok(0)
        }
    }
}

fn yes_no(value: bool) -> &'static str {
    if value {
        "да"
    } else {
        "нет"
    }
}

fn escape(value: &str) -> String {
    value.replace('\\', "\\\\").replace('"', "\\\"")
}
