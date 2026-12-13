#!/usr/bin/env bash
#
# Обёртка для совместимости со старыми ссылками:
#   sudo ./debian/setup-gtx1050.sh
# Делает то же самое, что debian/install.sh.
#
set -euo pipefail
SCRIPT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
exec "$SCRIPT_DIR/install.sh" "$@"
