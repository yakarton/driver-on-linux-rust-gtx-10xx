# gamerig

Игровой лаунчер, профилировщик и диагностика для NVIDIA на Arch Linux.
Основная цель — GTX 10xx (Pascal), но программа работает с любой NVIDIA,
для которой есть драйвер.

```
gamerig doctor                 # проверить драйвер, Vulkan, Proton, multilib
gamerig gpu                    # GPU, драйвер, VRAM, температура, частоты
gamerig perf on                # PowerMizer: максимальная производительность
gamerig color apply windows    # нейтральный цвет «как в Windows»
gamerig color apply vivid      # контраст и насыщенность для игр
gamerig profile list           # профили запуска
gamerig run competitive -- %command%
gamerig steam competitive      # строка Launch Options для Steam
```

---

## Честно о «своём драйвере»

Написать с нуля драйвер NVIDIA на Rust, который запускает игры так же, как
Windows, невозможно силами одного проекта:

* у NVIDIA нет публичной документации на программирование GPU (только
  проприетарный blob и частично открытые модули ядра для Turing+);
* игры на Windows используют Direct3D 12 и проприетарные расширения драйвера,
  а на Linux — Vulkan через DXVK/VKD3D/Proton. Это другой графический стек;
* «все функции драйвера» — это десятки миллионов строк кода, десятилетия
  тестирования и закрытые аппаратные интерфейсы (управление питанием,
  видеодекодеры, G-Sync, CUDA, NVENC).

Поэтому gamerig не заменяет драйвер, а делает то, что реально даёт
Windows-подобный результат: ставит правильную ветку проприетарного драйвера,
настраивает ядро и Proton, применяет цветокоррекцию уровня панели NVIDIA
и подбирает окружение для каждой игры.

## Что уже поддерживается

| Возможность | Как реализовано |
|---|---|
| Драйвер для Pascal (GTX 1050 и др.) | `nvidia-580xx-dkms` из AUR — последняя ветка с Pascal |
| Установка и миграция с обычного `nvidia` | `arch/install.sh` |
| KMS, Wayland, XWayland, HiDPI | `nvidia_drm.modeset=1 fbdev=1` |
| 32-битные библиотеки для Steam | включает `[multilib]`, ставит `lib32-*` |
| Гамма, контраст, яркость | XRandR gamma LUT по каждому CRTC |
| Цветовая температура | расчёт по CCT (Kim et al.) → sRGB |
| Digital Vibrance | `nvidia-settings`, диапазон -1024..1023 |
| Проверка драйвера/Vulkan/Proton | `gamerig doctor` |
| Мониторинг GPU и VRAM | `gamerig gpu` (nvidia-smi) |
| PowerMizer: максимум частот | `gamerig perf on` |
| Запуск с gamemode/mangohud | `gamerig run <профиль> -- ...` |
| Готовые Launch Options для Steam | `gamerig steam <профиль>` |
| Профили в TOML | `~/.config/gamerig/profiles.toml` |

## Установка

### 1. Драйвер

```bash
git clone https://github.com/yakarton/driver-on-linux-rust-gtx-10xx.git gamerig
cd gamerig
chmod +x arch/install.sh
sudo ./arch/install.sh
sudo reboot
```

Скрипт сам определит поколение GPU:

* Pascal, Maxwell, Volta (GTX 10xx, GTX 9xx, Titan X/V) → AUR-пакеты
  `nvidia-580xx-*`;
* Turing и новее (RTX, GTX 16xx) → обычные `nvidia-*` из репозитория.

Для AUR нужен `paru` или `yay`; если их нет, скрипт соберёт пакеты вручную
через `makepkg` (потребуется `base-devel` и `git`).

Флаги:

```bash
sudo ./arch/install.sh --yes        # без подтверждений
sudo ./arch/install.sh --dry-run    # показать план, ничего не менять
sudo ./arch/install.sh --no-build   # не собирать gamerig
```

### 2. Сборка gamerig вручную

```bash
cargo build --release
sudo install -Dm755 target/release/gamerig /usr/local/bin/gamerig
```

Зависимости: Rust 1.74+, `x11rb` (X11), `nvidia-settings` для Digital Vibrance.
На Linux X11-библиотеки подтягиваются пакетом `libxcb` (обычно уже есть).

### 3. Проверка

```bash
gamerig doctor
```

`doctor` проверяет:

* дистрибутив и ядро;
* X11/Wayland;
* наличие NVIDIA GPU и версию драйвера (предупредит, если ветка не та);
* `nvidia_drm.modeset` и `fbdev`;
* Vulkan ICD и устройство;
* 32-битные библиотеки и `[multilib]`;
* Proton и Proton-GE;
* `gamemoderun`, `mangohud`, `gamescope`, `steam`, `nvidia-settings`.

## GPU и питание

```bash
gamerig gpu              # имя, драйвер, VRAM, температура, загрузка, частоты, мощность
gamerig perf status      # текущий режим PowerMizer
gamerig perf on          # Prefer maximum performance
gamerig perf off         # Auto / адаптивный режим
```

`gpu` использует `nvidia-smi` и подсказывает, что делать при 2/4 GB VRAM.
`perf` меняет `GPUPowerMizerMode` через `nvidia-settings`; на ноутбуках
`perf on` повышает температуру и расход батареи.

## Цвет

```bash
gamerig color list
gamerig color apply windows
gamerig color apply vivid --gamma 0.95 --contrast 1.08
gamerig color apply warm --temperature 4500
gamerig color apply windows --vibrance 0
gamerig color reset
```

Встроенные цветовые профили:

| Профиль | Что делает |
|---|---|
| `windows` | нейтраль: gamma 1.0, contrast 1.0, 6500 K |
| `vivid` | gamma 0.95, contrast 1.06, Digital Vibrance 200 |
| `warm` | 5000 K, для вечера и фильмов |

Параметры:

* `--gamma` 0.5..2.5 — кривизна, > 1 светлее середину;
* `--contrast` 0.5..1.5;
* `--brightness` -50..50 (проценты);
* `--temperature` 3400..9000 K;
* `--vibrance` -1024..1023; `--no-vibrance` не трогать насыщенность.

### Как это работает

Гамма задаётся через XRandR `SetCrtcGamma` для каждого активного CRTC.
Таблица строится из трёх множителей:

1. контраст и яркость вокруг середины;
2. гамма-кривая;
3. множители каналов для выбранной температуры, нормированные на 6500 K.

Значения по умолчанию — строго единичные, потому что LUT применяется
к уже sRGB-кодированным значениям. Это и есть «как в Windows»: без
дополнительного затемнения и без синего оттенка.

Digital Vibrance выставляется через `nvidia-settings`:

```bash
nvidia-settings -a "[dpy:DP-0]/DigitalVibrance=200"
# запасной синтаксис для других версий:
nvidia-settings -a "[gpu:0]/DigitalVibrance[DP-0]=200"
```

0 — значение Windows по умолчанию, 1023 — максимум.

### Ограничения цвета

* **Wayland.** XRandR влияет только на XWayland. В нативном Wayland цветом
  управляет композитор (GNOME/KDE/Sway). `gamerig` предупредит об этом.
* **Эксклюзивный полноэкранный Vulkan** может перезахватывать LUT. Если цвет
  «слетает» при запуске игры — применяйте профиль после старта игры или
  используйте borderless-режим.
* **HDR** не поддерживается: LUT рассчитан на SDR.
* Изменения не постоянны: после перезагрузки/переподключения монитора нужно
  применить профиль снова. Для автозапуска есть `gamerig-color.service`.

### Автозапуск цвета

```bash
systemctl --user enable --now gamerig-color.service
```

Юнит лежит в `arch/gamerig-color.service` и по умолчанию применяет `windows`.
Профиль меняется через `systemctl --user edit gamerig-color.service`.

## Профили запуска

Файл: `~/.config/gamerig/profiles.toml` (или `--config <файл>`).
Создать пример:

```bash
gamerig profile init
gamerig profile path
```

Формат:

```toml
[color.my-color]
gamma = 1.0
contrast = 1.05
brightness = 0.0
temperature = 6500
digital_vibrance = 150

[profiles.my-game]
color = "my-color"      # имя из секции [color]
gamemode = true         # обернуть в gamemoderun, если установлен
mangohud = true         # добавить mangohud, если установлен
env = { DXVK_HUD = "fps,gpuload", PROTON_ENABLE_NVAPI = "1" }
```

Встроенные профили (`default`, `competitive`, `movie`) работают даже без файла;
ваши профили дополняют и переопределяют их.

Запуск:

```bash
gamerig run my-game -- ./game
gamerig run my-game -- %command%
```

`run` применяет цвет, добавляет окружение и оборачивает команду в
`gamemoderun`/`mangohud`, если они установлены. Если обёртки нет — будет
предупреждение, команда всё равно запустится.

Строка для Steam → Свойства → Параметры запуска:

```bash
gamerig steam competitive
# DXVK_HUD=fps gamemoderun mangohud %command%
```

## Почему игры всё ещё могут отличаться от Windows

| Причина | Что делать |
|---|---|
| DXVK/VKD3D транслируют Direct3D в Vulkan | включить Proton-GE, проверить `DXVK_HUD` |
| Шейдеры компилируются при первом запуске | подождать, включить `DXVK_ASYNC=1` (осторожно с античитом) |
| Античиты (EAC, BattlEye) не любят Proton | проверить ProtonDB, включить поддержку в Steam |
| HDR, G-Sync, RTX-функции | не поддерживаются на Pascal или в Proton |
| Частота кадров/композитор | `gamemode`, отключить композитор, gamescope |
| Цвет | `gamerig color apply`, Digital Vibrance |

## Структура проекта

```
gamerig/
├── Cargo.toml
├── src/
│   ├── main.rs      CLI
│   ├── color.rs     гамма, температура, Digital Vibrance
│   ├── profile.rs   конфигурация и профили
│   ├── doctor.rs    диагностика
│   ├── nvidia.rs    nvidia-smi и PowerMizer
│   ├── launch.rs    запуск и Launch Options
│   └── sys.rs       вспомогательные функции
├── examples/profiles.toml
└── arch/
    ├── install.sh
    ├── setup-gtx1050.sh   # совместимость, вызывает install.sh
    ├── 70-nvidia-gaming.conf
    └── gamerig-color.service
```

## Решение проблем

**Чёрный экран после установки драйвера.**
Загрузитесь в консоль (Ctrl+Alt+F3), проверьте `dmesg | grep -i nvidia`.
Уберите `70-nvidia-gaming.conf`, выполните `mkinitcpio -P` и перезагрузитесь.

**`nvidia-smi` не работает.**
Проверьте, что не установлены одновременно `nvidia` и `nvidia-580xx-*`:
`pacman -Qs nvidia`. Пересоберите initramfs.

**Steam не запускает 32-битные игры.**
Включите `[multilib]` и установите `lib32-nvidia-580xx-utils`,
`lib32-vulkan-icd-loader`.

**Vulkan не видит NVIDIA.**
Проверьте `/usr/share/vulkan/icd.d/nvidia_icd.json` и перезагрузку после
установки драйвера. `vulkaninfo --summary` должен показать устройство NVIDIA.

**Цвет не применяется.**
Убедитесь, что сессия X11 (`echo $XDG_SESSION_TYPE`), `DISPLAY` задан, а
монитор активен. В Wayland gamerig меняет только XWayland.

**Digital Vibrance не применяется.**
Проверьте `nvidia-settings -q all | grep -i vibrance` и имя выхода
(`xrandr --query`). Некоторые драйверы понимают только синтаксис
`[gpu:0]/DigitalVibrance[DP-0]`.

## Лицензия

MIT.
