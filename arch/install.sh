#!/usr/bin/env bash
#
# gamerig: установка драйвера NVIDIA и окружения для игр на Arch Linux.
#
# Скрипт рассчитан на Arch Linux и родственные дистрибутивы (Manjaro, EndeavourOS).
# Что он делает:
#   1. Определяет поколение GPU и выбирает правильную ветку драйвера.
#   2. Включает репозиторий [multilib] (нужен для Steam/Proton).
#   3. Удаляет конфликтующие пакеты NVIDIA.
#   4. Устанавливает драйвер (для Pascal/Maxwell/Volta — legacy 580xx из AUR).
#   5. Кладёт /etc/modprobe.d/70-nvidia-gaming.conf.
#   6. Собирает и устанавливает gamerig в /usr/local/bin.
#   7. Создаёт пример конфигурации и пользовательский systemd-юнит.
#
# Использование:
#   sudo ./arch/install.sh              # спросит подтверждение
#   sudo ./arch/install.sh --yes        # без вопросов
#   sudo ./arch/install.sh --dry-run    # только показать, что будет сделано
#   sudo ./arch/install.sh --no-build   # не собирать gamerig
#
set -euo pipefail

ASSUME_YES=0
DRY_RUN=0
BUILD=1

SCRIPT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
PROJECT_DIR="$(dirname -- "$SCRIPT_DIR")"

log()  { printf '\033[1;34m==>\033[0m %s\n' "$*"; }
warn() { printf '\033[1;33m[!]\033[0m %s\n' "$*"; }
die()  { printf '\033[1;31m[x]\033[0m %s\n' "$*" >&2; exit 1; }

run() {
    if (( DRY_RUN )); then
        printf '    + %s\n' "$*"
    else
        "$@"
    fi
}

for arg in "$@"; do
    case "$arg" in
        -y|--yes)      ASSUME_YES=1 ;;
        -n|--dry-run)  DRY_RUN=1 ;;
        --no-build)    BUILD=0 ;;
        -h|--help)
            sed -n '3,26p' "$0" | sed 's/^# \{0,1\}//'
            exit 0
            ;;
        *) die "неизвестный аргумент: $arg (см. --help)" ;;
    esac
done

# --- Проверки окружения -----------------------------------------------------

[[ $EUID -eq 0 ]] || die "запустите через sudo: sudo $0"

if [[ -n "${SUDO_USER:-}" && "${SUDO_USER}" != "root" ]]; then
    TARGET_USER="$SUDO_USER"
elif [[ -n "${USER:-}" && "${USER}" != "root" ]]; then
    TARGET_USER="$USER"
else
    TARGET_USER="$(logname 2>/dev/null || true)"
fi
[[ -n "${TARGET_USER:-}" ]] || die "не удалось определить обычного пользователя (запускайте через sudo)"
TARGET_HOME="$(getent passwd "$TARGET_USER" | cut -d: -f6)"
[[ -d "$TARGET_HOME" ]] || die "не найден домашний каталог пользователя $TARGET_USER"

[[ -f /etc/arch-release ]] || warn "это не Arch Linux — скрипт может не сработать"

for bin in lspci pacman; do
    command -v "$bin" >/dev/null 2>&1 || die "не найдена команда '$bin' (pacman -S pciutils)"
done

as_user() {
    if (( DRY_RUN )); then
        printf '    + (от %s) %s\n' "$TARGET_USER" "$*"
    else
        sudo -u "$TARGET_USER" -H "$@"
    fi
}

confirm() {
    (( ASSUME_YES )) && return 0
    local answer
    read -r -p "$1 [y/N] " answer
    [[ "$answer" =~ ^[YyДд]$ ]]
}

# --- Определение GPU --------------------------------------------------------

GPU_LINES="$(lspci -nn | grep -Ei 'vga|3d controller|display controller' | grep -i nvidia || true)"

if [[ -z "$GPU_LINES" ]]; then
    die "NVIDIA GPU не найдена. Проверьте lspci -nn и настройки BIOS."
fi

log "Найденные GPU:"
printf '    %s\n' "$GPU_LINES"

# Карты, для которых актуальна только ветка 580xx (Pascal и старше).
LEGACY_MARKERS='GTX 10|GT 10|GTX 9|GT 9|GTX 745|MX1|MX2|MX3|QUADRO P|QUADRO M|QUADRO K|TESLA P|TESLA M|TESLA V|TITAN X|TITAN V'
if grep -Eqi "$LEGACY_MARKERS" <<<"$GPU_LINES"; then
    LEGACY=1
    GPU_FAMILY="Pascal/Maxwell/Volta"
else
    LEGACY=0
    GPU_FAMILY="Turing или новее"
fi

if (( LEGACY )); then
    # ВАЖНО: порядок важен для ручной сборки — сначала -utils, потом -dkms.
    DRIVER_PKGS=(nvidia-580xx-utils nvidia-580xx-dkms nvidia-580xx-settings
                 opencl-nvidia-580xx lib32-nvidia-580xx-utils lib32-opencl-nvidia-580xx)
    CONFLICT_PKGS=(nvidia nvidia-lts nvidia-dkms nvidia-open nvidia-open-dkms
                   nvidia-utils lib32-nvidia-utils nvidia-settings
                   opencl-nvidia lib32-opencl-nvidia)
    AUR_PKGS=("${DRIVER_PKGS[@]}")
    REPO_PKGS=()
else
    DRIVER_PKGS=(nvidia-dkms nvidia-utils nvidia-settings
                 opencl-nvidia lib32-nvidia-utils lib32-opencl-nvidia)
    CONFLICT_PKGS=(nvidia-580xx-dkms nvidia-580xx-utils nvidia-580xx-settings
                   opencl-nvidia-580xx lib32-nvidia-580xx-utils lib32-opencl-nvidia-580xx)
    AUR_PKGS=()
    REPO_PKGS=("${DRIVER_PKGS[@]}")
fi

log "Поколение GPU: $GPU_FAMILY"
log "Ветка драйвера: $( (( LEGACY )) && echo '580xx (legacy, AUR)' || echo 'актуальная (репозиторий)' )"

if (( DRY_RUN )); then
    log "DRY-RUN: изменения в систему вноситься не будут."
fi

confirm "Продолжить установку?" || { log "Отменено."; exit 0; }

# --- multilib ---------------------------------------------------------------

if ! grep -Eq '^[[:space:]]*\[multilib\]' /etc/pacman.conf \
   || ! grep -A3 -E '^[[:space:]]*\[multilib\]' /etc/pacman.conf | grep -Eq '^[[:space:]]*Include'; then
    log "Включаю репозиторий [multilib]"
    if (( ! DRY_RUN )); then
        cp -a /etc/pacman.conf "/etc/pacman.conf.bak.$(date +%Y%m%d-%H%M%S)"
        # Раскомментировать [multilib] и следующую за ним строку Include.
        sed -i '/^[[:space:]]*#\[multilib\]/,/^[[:space:]]*#Include/ s/^[[:space:]]*#//' /etc/pacman.conf
        if ! grep -Eq '^[[:space:]]*\[multilib\]' /etc/pacman.conf \
           || ! grep -A3 -E '^[[:space:]]*\[multilib\]' /etc/pacman.conf | grep -Eq '^[[:space:]]*Include'; then
            die "не удалось включить [multilib]; добавьте вручную в /etc/pacman.conf"
        fi
    fi
else
    log "[multilib] уже включён"
fi

run pacman -Syu --noconfirm

# --- Удаление конфликтующих пакетов ----------------------------------------

INSTALLED_CONFLICTS=()
for pkg in "${CONFLICT_PKGS[@]}"; do
    if pacman -Qq "$pkg" &>/dev/null; then
        INSTALLED_CONFLICTS+=("$pkg")
    fi
done
if (( ${#INSTALLED_CONFLICTS[@]} )); then
    log "Удаляю конфликтующие пакеты: ${INSTALLED_CONFLICTS[*]}"
    run pacman -Rns --noconfirm "${INSTALLED_CONFLICTS[@]}" || warn "часть пакетов удалить не удалось"
fi

# --- Установка драйвера -----------------------------------------------------

if (( ${#REPO_PKGS[@]} )); then
    log "Устанавливаю драйвер из репозитория"
    run pacman -S --needed --noconfirm "${REPO_PKGS[@]}"
fi

if (( ${#AUR_PKGS[@]} )); then
    HELPER=""
    for candidate in paru yay; do
        if command -v "$candidate" >/dev/null 2>&1; then
            HELPER="$candidate"
            break
        fi
    done

    if [[ -n "$HELPER" ]]; then
        log "Устанавливаю AUR-пакеты через $HELPER (от $TARGET_USER)"
        run pacman -S --needed --noconfirm dkms linux-headers
        as_user "$HELPER" -S --needed --noconfirm "${AUR_PKGS[@]}"
    else
        warn "paru/yay не найдены — собираю AUR-пакеты вручную (нужен пакет base-devel)"
        run pacman -S --needed --noconfirm base-devel git dkms linux-headers
        BUILD_DIR="$(mktemp -d)"
        trap 'rm -rf "$BUILD_DIR"' EXIT
        for pkg in "${AUR_PKGS[@]}"; do
            log "Сборка $pkg"
            if (( ! DRY_RUN )); then
                as_user git clone --depth=1 "https://aur.archlinux.org/${pkg}.git" "$BUILD_DIR/$pkg"
                ( cd "$BUILD_DIR/$pkg" && as_user makepkg -si --noconfirm )
            fi
        done
    fi
fi

# --- Проверка версии драйвера ----------------------------------------------

if (( LEGACY )) && pacman -Qq nvidia-580xx-utils &>/dev/null; then
    INSTALLED_DRIVER="$(pacman -Q nvidia-580xx-utils | awk '{print $2}')"
    log "Установлен nvidia-580xx-utils $INSTALLED_DRIVER (ветка 580 — последняя с Pascal)"
    if [[ "${INSTALLED_DRIVER%%-*}" != 580.* ]]; then
        warn "ожидалась ветка 580.x, а установлена $INSTALLED_DRIVER — проверьте AUR"
    fi
fi

# --- Конфигурация модулей ---------------------------------------------------

log "Устанавливаю /etc/modprobe.d/70-nvidia-gaming.conf"
if (( DRY_RUN )); then
    printf '    + install -m644 %s /etc/modprobe.d/70-nvidia-gaming.conf\n' "$SCRIPT_DIR/70-nvidia-gaming.conf"
else
    install -Dm644 "$SCRIPT_DIR/70-nvidia-gaming.conf" /etc/modprobe.d/70-nvidia-gaming.conf
fi

# --- Сборка и установка gamerig --------------------------------------------

if (( BUILD )); then
    if command -v cargo >/dev/null 2>&1; then
        log "Собираю gamerig (release)"
        if (( DRY_RUN )); then
            printf '    + cargo build --release (в %s)\n' "$PROJECT_DIR"
        else
            as_user cargo build --release --manifest-path "$PROJECT_DIR/Cargo.toml"
            install -Dm755 "$PROJECT_DIR/target/release/gamerig" /usr/local/bin/gamerig
        fi
    elif [[ -x "$PROJECT_DIR/target/release/gamerig" ]]; then
        log "cargo не найден, ставлю готовый бинарник"
        run install -Dm755 "$PROJECT_DIR/target/release/gamerig" /usr/local/bin/gamerig
    else
        warn "cargo не найден — gamerig не собран. Установите rust и выполните:"
        warn "  cargo build --release && sudo install -Dm755 target/release/gamerig /usr/local/bin/gamerig"
    fi
fi

# --- Пользовательские файлы -------------------------------------------------

USER_CONFIG_DIR="$TARGET_HOME/.config/gamerig"
if [[ ! -f "$USER_CONFIG_DIR/profiles.toml" ]]; then
    log "Создаю пример конфигурации $USER_CONFIG_DIR/profiles.toml"
    if (( ! DRY_RUN )); then
        install -d -o "$TARGET_USER" -g "$(id -gn "$TARGET_USER")" "$USER_CONFIG_DIR"
        install -m644 -o "$TARGET_USER" -g "$(id -gn "$TARGET_USER")" \
            "$PROJECT_DIR/examples/profiles.toml" "$USER_CONFIG_DIR/profiles.toml"
    fi
fi

USER_UNIT_DIR="$TARGET_HOME/.config/systemd/user"
log "Устанавливаю пользовательский юнит gamerig-color.service"
if (( DRY_RUN )); then
    printf '    + install -m644 %s %s/\n' "$SCRIPT_DIR/gamerig-color.service" "$USER_UNIT_DIR"
else
    install -d -o "$TARGET_USER" -g "$(id -gn "$TARGET_USER")" "$USER_UNIT_DIR"
    install -m644 -o "$TARGET_USER" -g "$(id -gn "$TARGET_USER")" \
        "$SCRIPT_DIR/gamerig-color.service" "$USER_UNIT_DIR/gamerig-color.service"
fi

# --- Initramfs --------------------------------------------------------------

log "Пересобираю initramfs (mkinitcpio -P)"
run mkinitcpio -P

# --- Итог -------------------------------------------------------------------

cat <<EOF

Готово.

Дальше:
  1. Перезагрузитесь: sudo reboot
  2. Проверьте окружение: gamerig doctor
  3. Посмотрите профили:  gamerig profile list
  4. Примените цвет:      gamerig color apply windows
  5. Автозапуск цвета:    systemctl --user enable --now gamerig-color.service

Если после перезагрузки чёрный экран:
  - загрузитесь в консоль (Ctrl+Alt+F3);
  - проверьте dmesg | grep -i nvidia;
  - при необходимости уберите /etc/modprobe.d/70-nvidia-gaming.conf
    и пересоберите initramfs: sudo mkinitcpio -P.
EOF
