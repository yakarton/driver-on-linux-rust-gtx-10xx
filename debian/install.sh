#!/usr/bin/env bash
#
# gamerig: самый свежий драйвер NVIDIA для Pascal (GTX 10xx) на Debian.
#
# Зачем этот скрипт:
#   В репозитории Debian 13 (trixie) лежит ветка 550.163.01 — она работает
#   с GTX 1050, но это не самая новая ветка. Ветки 590/595/610 уже НЕ
#   поддерживают Pascal (GTX 10xx). Последняя ветка с Pascal — 580.
#   Поэтому максимум для GTX 1050 — официальный .run 580.196.11 + DKMS.
#
# Что делает скрипт:
#   1. Проверяет GPU, Debian и Secure Boot.
#   2. Ставит зависимости сборки (dkms, заголовки ядра, gcc, make).
#   3. Удаляет apt-пакеты NVIDIA, чтобы не смешивать их с .run.
#   4. Отключает nouveau и собирает initramfs.
#   5. Скачивает официальный NVIDIA-Linux-x86_64-580.196.11.run.
#   6. Ставит его с DKMS (модуль пересобирается при обновлении ядра).
#   7. Кладёт /etc/modprobe.d/70-nvidia-gaming.conf.
#
# Использование:
#   sudo ./debian/install.sh                 # спросит подтверждение
#   sudo ./debian/install.sh --yes           # без вопросов
#   sudo ./debian/install.sh --dry-run       # показать план
#   sudo ./debian/install.sh --version 580.196.11
#   sudo ./debian/install.sh --run-file ./NVIDIA-Linux-x86_64-580.196.11.run
#   sudo ./debian/install.sh --uninstall     # удалить .run-драйвер
#
set -euo pipefail

DRIVER_VERSION="${GAMERIG_DRIVER_VERSION:-580.196.11}"
BASE_URL="https://us.download.nvidia.com/XFree86/Linux-x86_64"
RUN_FILE=""
ASSUME_YES=0
DRY_RUN=0
UNINSTALL=0
ALLOW_SECURE_BOOT=0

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

while [[ $# -gt 0 ]]; do
    case "$1" in
        -y|--yes)                 ASSUME_YES=1 ;;
        -n|--dry-run)             DRY_RUN=1 ;;
        --allow-secure-boot)      ALLOW_SECURE_BOOT=1 ;;
        --uninstall)              UNINSTALL=1 ;;
        --version)                shift; DRIVER_VERSION="${1:-}" ;;
        --run-file)               shift; RUN_FILE="${1:-}" ;;
        -h|--help)
            sed -n '3,26p' "$0" | sed 's/^# \{0,1\}//'
            exit 0
            ;;
        *) die "неизвестный аргумент: $1 (см. --help)" ;;
    esac
    shift
done

confirm() {
    (( ASSUME_YES )) && return 0
    local answer
    read -r -p "$1 [y/N] " answer
    [[ "$answer" =~ ^[YyДд]$ ]]
}

# --- Проверки окружения -----------------------------------------------------

[[ $EUID -eq 0 ]] || die "запустите через sudo: sudo $0"
command -v apt-get >/dev/null 2>&1 || die "не найден apt-get — этот скрипт для Debian/Ubuntu"

if [[ ! -r /etc/debian_version ]]; then
    warn "это не Debian (нет /etc/debian_version)"
    warn "на Ubuntu скрипт обычно тоже работает, но не тестировался"
fi

if (( UNINSTALL )); then
    log "Удаляю драйвер, установленный через .run"
    if command -v nvidia-uninstall >/dev/null 2>&1; then
        run nvidia-uninstall --silent
    else
        die "nvidia-uninstall не найден — драйвер .run не установлен"
    fi
    run rm -f /etc/modprobe.d/70-nvidia-gaming.conf
    if [[ -f /etc/dkms/framework.conf ]] \
       && grep -q '^# gamerig: MOK-подпись для DKMS$' /etc/dkms/framework.conf; then
        run sed -i '/^# gamerig: MOK-подпись для DKMS$/,+2d' /etc/dkms/framework.conf
    fi
    run update-initramfs -u -k all
    log "Готово. Вернуть драйвер Debian: sudo apt install nvidia-driver"
    exit 0
fi

[[ -n "$DRIVER_VERSION" ]] || die "пустая версия драйвера (--version)"
[[ "$DRIVER_VERSION" =~ ^580\.[0-9]+\.[0-9]+$ ]] \
    || die "для Pascal нужна ветка 580.x.x, а не '$DRIVER_VERSION'"

# --- Зависимости для проверки и сборки --------------------------------------

log "Ставлю базовые пакеты"
run apt-get update
run apt-get install -y --no-install-recommends \
    ca-certificates curl pciutils mokutil

# --- Определение GPU --------------------------------------------------------

GPU_LINES="$(lspci -nn 2>/dev/null | grep -Ei 'vga|3d controller|display controller' | grep -i nvidia || true)"
[[ -n "$GPU_LINES" ]] || die "NVIDIA GPU не найдена. Проверьте lspci -nn и настройки BIOS."

log "Найденные GPU:"
printf '    %s\n' "$GPU_LINES"

LEGACY_MARKERS='GTX 10|GT 10|GTX 9|GT 9|GTX 745|MX1|MX2|MX3|QUADRO P|QUADRO M|QUADRO K|TESLA P|TESLA M|TESLA V|TITAN X|TITAN V'
if ! grep -Eqi "$LEGACY_MARKERS" <<<"$GPU_LINES"; then
    warn "похоже, это Turing или новее, а не Pascal/Maxwell/Volta."
    warn "Для такой карты не нужен legacy-.run: поставьте nvidia-driver из репозитория Debian."
    confirm "Всё равно продолжить?" || { log "Отменено."; exit 0; }
fi

# --- Secure Boot ------------------------------------------------------------

if command -v mokutil >/dev/null 2>&1 && mokutil --sb-state 2>/dev/null | grep -qi 'enabled'; then
    warn "Secure Boot включён: неподписанный модуль ядра не загрузится."
    if (( ! ALLOW_SECURE_BOOT )); then
        cat <<'EOF'

Варианты:
  1. Отключить Secure Boot в BIOS/UEFI (проще всего для домашней машины).
  2. Оставить Secure Boot и заранее подготовить MOK-ключ:
        sudo apt install shim-signed mokutil
        sudo update-secureboot-policy --enroll-key
        sudo reboot        # в меню MOK: Enroll MOK -> Continue -> пароль
     После этого повторите запуск с флагом --allow-secure-boot.

EOF
        die "остановлено из-за Secure Boot (см. варианты выше)"
    fi
    log "Secure Boot включён, продолжаю по --allow-secure-boot"
fi

if (( DRY_RUN )); then
    log "DRY-RUN: изменения в систему вноситься не будут."
fi

confirm "Поставить NVIDIA $DRIVER_VERSION (ветка 580, DKMS)?" \
    || { log "Отменено."; exit 0; }

# --- Пакеты сборки ----------------------------------------------------------

log "Ставлю зависимости сборки ядерного модуля"
run apt-get install -y --no-install-recommends \
    build-essential dkms pkg-config libglvnd-dev

if ! run apt-get install -y --no-install-recommends "linux-headers-$(uname -r)"; then
    warn "нет пакета linux-headers-$(uname -r), пробую linux-headers-amd64"
    run apt-get install -y --no-install-recommends linux-headers-amd64
fi

if (( ! DRY_RUN )); then
    [[ -d "/lib/modules/$(uname -r)/build" ]] \
        || die "нет заголовков для ядра $(uname -r). Установите linux-headers-$(uname -r) и повторите."
fi

if ! dpkg --print-foreign-architectures | grep -qx i386; then
    warn "архитектура i386 не включена — 32-битные библиотеки для Steam не соберутся."
    warn "включите заранее: sudo dpkg --add-architecture i386"
    warn "                 sudo apt update && sudo apt install libc6:i386"
fi

# --- Удаление apt-драйверов -------------------------------------------------

mapfile -t OLD_PKGS < <(
    dpkg-query -W -f='${Package}\t${db:Status-Abbrev}\n' 2>/dev/null \
        | awk -F'\t' '$2 ~ /^ii/ {print $1}' \
        | grep -E '^(nvidia-|libnvidia-|libcuda1|xserver-xorg-video-nvidia|libgl1-nvidia|libglx-nvidia|libegl-nvidia|libgles-nvidia)' \
        | grep -Ev '^(nvidia-container|nvidia-cdi|libnvidia-egl-wayland1|libnvidia-egl-gbm1)$' \
        || true
)

if (( ${#OLD_PKGS[@]} )); then
    log "Найдены apt-пакеты NVIDIA (их нужно убрать, чтобы не смешивать с .run):"
    printf '    %s\n' "${OLD_PKGS[@]}"
    confirm "Удалить эти пакеты?" || { log "Отменено."; exit 0; }
    run apt-get purge -y "${OLD_PKGS[@]}"
    run apt-get autoremove -y
    # Эти библиотеки не привязаны к версии драйвера и нужны для Wayland:
    run apt-get install -y --no-install-recommends libnvidia-egl-wayland1 || true
fi

# --- nouveau ----------------------------------------------------------------

log "Отключаю nouveau"
if (( DRY_RUN )); then
    printf '    + запись /etc/modprobe.d/blacklist-nouveau.conf\n'
else
    cat >/etc/modprobe.d/blacklist-nouveau.conf <<'EOF'
# gamerig: nouveau не должен загружаться вместе с проприетарным драйвером.
blacklist nouveau
options nouveau modeset=0
EOF
fi
run update-initramfs -u -k all

# --- Освобождение GPU -------------------------------------------------------

log "Останавливаю графическую сессию"
run systemctl stop display-manager.service || true

for mod in nvidia_drm nvidia_modeset nvidia nouveau; do
    run modprobe -r "$mod" 2>/dev/null || true
done

if (( ! DRY_RUN )) && lsmod | grep -Eq '^(nouveau|nvidia)'; then
    warn "модули nouveau/nvidia всё ещё загружены (их держит консоль/DRM)."
    warn "Это нормально: новый драйвер включится после перезагрузки."
fi

# --- Загрузка .run ----------------------------------------------------------

run mkdir -p /var/cache/gamerig

if [[ -z "$RUN_FILE" ]]; then
    RUN_FILE="/var/cache/gamerig/NVIDIA-Linux-x86_64-${DRIVER_VERSION}.run"
    URL="${BASE_URL}/${DRIVER_VERSION}/NVIDIA-Linux-x86_64-${DRIVER_VERSION}.run"
    if [[ ! -s "$RUN_FILE" ]]; then
        log "Скачиваю $URL"
        run curl -fL --retry 3 --connect-timeout 30 -o "$RUN_FILE.part" "$URL"
        run mv "$RUN_FILE.part" "$RUN_FILE"
    else
        log "Использую уже скачанный $RUN_FILE"
    fi
else
    [[ -f "$RUN_FILE" ]] || die "файл не найден: $RUN_FILE"
    log "Использую локальный $RUN_FILE"
fi

[[ -n "$RUN_FILE" ]] || die "не удалось определить путь к .run"

if (( ! DRY_RUN )); then
    log "SHA256 установщика:"
    sha256sum "$RUN_FILE"
    log "Проверяю целостность архива"
    sh "$RUN_FILE" --check
fi

# --- Установка --------------------------------------------------------------

SIGN_ARGS=()
MOK_KEY="/var/lib/shim-signed/mok/MOK.priv"
MOK_CERT="/var/lib/shim-signed/mok/MOK.der"
DKMS_CONF="/etc/dkms/framework.conf"
if [[ -f "$MOK_KEY" && -f "$MOK_CERT" ]]; then
    log "Нашёл MOK-ключ Debian — модуль будет подписан"
    SIGN_ARGS=(
        "--module-signing-secret-key=$MOK_KEY"
        "--module-signing-public-key=$MOK_CERT"
    )
    # Чтобы DKMS подписывал модуль и при будущих обновлениях ядра.
    if (( ! DRY_RUN )) && [[ -f "$DKMS_CONF" ]] && ! grep -q '^mok_signing_key=' "$DKMS_CONF"; then
        cat >>"$DKMS_CONF" <<EOF

# gamerig: MOK-подпись для DKMS
mok_signing_key="$MOK_KEY"
mok_certificate="$MOK_CERT"
EOF
    fi
fi

log "Устанавливаю NVIDIA $DRIVER_VERSION с DKMS"
run sh "$RUN_FILE" -s --dkms --ui=none --no-x-check --no-nouveau-check "${SIGN_ARGS[@]}"

# --- Конфигурация модулей ---------------------------------------------------

CONF_SRC="$PROJECT_DIR/arch/70-nvidia-gaming.conf"
if [[ -f "$CONF_SRC" ]]; then
    log "Устанавливаю /etc/modprobe.d/70-nvidia-gaming.conf"
    run install -Dm644 "$CONF_SRC" /etc/modprobe.d/70-nvidia-gaming.conf
else
    warn "не найден $CONF_SRC — пропускаю настройку modprobe"
fi

run update-initramfs -u -k all

# --- Итог -------------------------------------------------------------------

log "Проверка установленного драйвера"
if (( ! DRY_RUN )); then
    if command -v nvidia-smi >/dev/null 2>&1; then
        nvidia-smi --query-gpu=name,driver_version --format=csv,noheader || true
    else
        warn "nvidia-smi пока не работает — это нормально до перезагрузки"
    fi
fi

cat <<EOF

Готово. Драйвер NVIDIA $DRIVER_VERSION установлен в /usr.

Дальше:
  1. Перезагрузитесь: sudo reboot
  2. Проверьте:       nvidia-smi
  3. Диагностика:     gamerig doctor
  4. Цвет:            gamerig color apply windows

Если после перезагрузки чёрный экран:
  - Ctrl+Alt+F3, затем dmesg | grep -i nvidia;
  - вернуть драйвер Debian: sudo ./debian/install.sh --uninstall
    и sudo apt install nvidia-driver.

Обновление ядра: модуль пересобирается автоматически через DKMS.
Если DKMS не собрался после большого обновления ядра — запустите
  sudo dkms autoinstall
и проверьте /var/lib/dkms/nvidia/*/build/make.log.
EOF
