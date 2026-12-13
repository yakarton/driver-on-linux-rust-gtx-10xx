# gamerig

Игровой лаунчер, профилировщик и диагностика для NVIDIA на Arch Linux и Debian.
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

## Самый свежий драйвер для GTX 1050

GTX 1050 — это GP107 (Pascal). NVIDIA закрыла поддержку Pascal в ветке 590:
в списке поддерживаемых карт 590.48.01 уже нет ни одного `1C8x`, а в
580.196.11 все они есть (GTX 1050: `1C81`, `1C8D`, `1C91`, `1C92`).

Поэтому «максимально свежий драйвер» для этой карты — **580.196.11**,
и он же последний. Более новые 590/595/610 на GTX 1050 просто не встанут.

| Где | Что доступно | Версия |
|---|---|---|
| NVIDIA (официальный `.run`) | ветка 580, максимум для Pascal | **580.196.11** |
| Arch Linux, AUR | `nvidia-580xx-*` | **580.196.11** |
| Debian 13 trixie, `apt` | `nvidia-driver` | 550.163.01 |
| Debian 13 backports | `nvidia-driver` | 550.163.01~bpo13 |
| Debian 12 bookworm | `nvidia-driver` | 535.x |
| 590 / 595 / 610 | Pascal не поддерживается | — |

Проверить самому:

```bash
# есть ли GTX 1050 в списке 580.196.11
curl -s https://download.nvidia.com/XFree86/Linux-x86_64/580.196.11/README/supportedchips.html \
  | grep -i "GTX 1050"

# а в 590 её уже нет
curl -s https://download.nvidia.com/XFree86/Linux-x86_64/590.48.01/README/supportedchips.html \
  | grep -ci "GTX 1050"
```

На Arch скрипт `arch/install.sh` ставит ровно эту ветку из AUR.
На Debian в репозитории 580 нет, поэтому `debian/install.sh` ставит
официальный `.run` с DKMS.

## Что уже поддерживается

| Возможность | Как реализовано |
|---|---|
| Драйвер для Pascal (GTX 1050 и др.) | Arch: `nvidia-580xx-dkms` из AUR; Debian: официальный `.run` 580.196.11 — последняя ветка с Pascal |
| Установка и миграция с обычного `nvidia` | `arch/install.sh`, `debian/install.sh` |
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

### Arch Linux (рекомендуется для игр)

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

Ожидаемая версия для Pascal — **580.196.11** (AUR `nvidia-580xx-*`). Это
последняя ветка, где GTX 1050 ещё поддерживается; в 590 и новее её уже нет.

Флаги:

```bash
sudo ./arch/install.sh --yes        # без подтверждений
sudo ./arch/install.sh --dry-run    # показать план, ничего не менять
sudo ./arch/install.sh --no-build   # не собирать gamerig
```

### Debian 13 (trixie): ветка 580 из официального `.run`

В репозитории Debian ветки 580 нет (там 550.163.01), поэтому скрипт ставит
официальный установщик NVIDIA 580.196.11 с DKMS. Это тот же бинарник
драйвера, что и в AUR, просто упакованный иначе.

```bash
git clone https://github.com/yakarton/driver-on-linux-rust-gtx-10xx.git gamerig
cd gamerig
chmod +x debian/install.sh
sudo ./debian/install.sh
sudo reboot
```

Скрипт:

* ставит `dkms`, `gcc`, `make` и заголовки текущего ядра;
* убирает apt-пакеты NVIDIA, чтобы не смешивать их с `.run`;
* отключает `nouveau`, обновляет initramfs;
* качает `NVIDIA-Linux-x86_64-580.196.11.run`, проверяет архив (`--check`)
  и ставит его с `--dkms` (модуль сам пересобирается при обновлении ядра);
* подписывает модуль MOK-ключом Debian, если он найден, и прописывает его
  в `/etc/dkms/framework.conf`, чтобы подпись работала после обновлений ядра;
* кладёт `/etc/modprobe.d/70-nvidia-gaming.conf`.

Флаги:

```bash
sudo ./debian/install.sh --yes                 # без подтверждений
sudo ./debian/install.sh --dry-run             # показать план
sudo ./debian/install.sh --version 580.196.11  # другая версия ветки 580
sudo ./debian/install.sh --run-file ./NVIDIA-Linux-x86_64-580.196.11.run
sudo ./debian/install.sh --allow-secure-boot   # ставить при включённом SB
sudo ./debian/install.sh --uninstall           # удалить .run-драйвер
```

Важные ограничения Debian:

* **Secure Boot.** Нужен подписанный модуль: либо выключите Secure Boot,
  либо заранее зарегистрируйте MOK-ключ (`update-secureboot-policy --enroll-key`)
  и запускайте с `--allow-secure-boot`.
* **Ядро из backports.** Заголовки и драйвер должны быть от одного ядра.
  Скрипт ставит `linux-headers-$(uname -r)`, но при ядре из backports
  сначала обновите headers из того же репозитория.
* **Первый запуск.** Если `nouveau` или старый драйвер ещё держат консоль,
  это не мешает установке: новый модуль включится после перезагрузки.
* **Wayland.** В 580 explicit sync есть, но `gamerig color` всё равно
  работает только в X11 / XWayland. Для полного эффекта выбирайте сессию Xorg.
* **Steam и 32-битные игры.** Включите i386 *до* установки драйвера, иначе
  `.run` не соберёт 32-битные библиотеки:
  ```bash
  sudo dpkg --add-architecture i386
  sudo apt update && sudo apt install libc6:i386
  ```

### Сборка gamerig вручную

```bash
cargo build --release
sudo install -Dm755 target/release/gamerig /usr/local/bin/gamerig
```

Зависимости: Rust 1.74+, `x11rb` (X11), `nvidia-settings` для Digital Vibrance.
На Linux X11-библиотеки подтягиваются пакетом `libxcb` (обычно уже есть).

### Проверка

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
На Debian скопируйте его в `~/.config/systemd/user/` вручную.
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
├── arch/
│   ├── install.sh
│   ├── setup-gtx1050.sh   # совместимость, вызывает install.sh
│   ├── 70-nvidia-gaming.conf
│   └── gamerig-color.service
└── debian/
    ├── install.sh        # официальный .run 580.196.11 + DKMS
    └── setup-gtx1050.sh  # совместимость, вызывает install.sh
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

**Debian: после обновления ядра драйвер не загрузился.**
```bash
dkms status
sudo dkms autoinstall
sudo apt install linux-headers-$(uname -r)
```
Если ядро обновилось на мажорно новую ветку, DKMS может не собрать 580 —
загрузитесь в старое ядро (GRUB → Advanced) и дождитесь патча NVIDIA.

**Debian: `nvidia-smi` не работает, в `dmesg` ошибка про подпись модуля.**
Включён Secure Boot. Либо выключите его, либо зарегистрируйте MOK:
```bash
sudo mokutil --sb-state
sudo ./debian/install.sh --uninstall
sudo update-secureboot-policy --enroll-key
sudo reboot     # Enroll MOK -> Continue
sudo ./debian/install.sh --allow-secure-boot
```

**Debian: хочу вернуться на драйвер из репозитория.**
```bash
sudo ./debian/install.sh --uninstall
sudo apt install nvidia-driver
sudo reboot
```

## Лицензия

MIT.
