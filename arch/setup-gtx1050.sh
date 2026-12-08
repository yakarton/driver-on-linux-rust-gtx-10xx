#!/usr/bin/env bash
# Старое имя установщика для GTX 1050.
# Оставлено для совместимости: теперь это тонкая обёртка над arch/install.sh,
# чтобы не поддерживать две расходящиеся версии установки.
#
# Можно запускать от обычного пользователя — скрипт сам вызовет sudo:
#   ./arch/setup-gtx1050.sh
#   ./arch/setup-gtx1050.sh --dry-run
set -euo pipefail

SCRIPT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
INSTALLER="$SCRIPT_DIR/install.sh"

[[ -x "$INSTALLER" ]] || chmod +x "$INSTALLER"

if [[ $EUID -ne 0 ]]; then
    exec sudo -- "$INSTALLER" "$@"
fi

exec "$INSTALLER" "$@"
