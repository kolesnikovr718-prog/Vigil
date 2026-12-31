#!/bin/sh
# Автотест интерфейса: sh scripts/ui-test.sh [путь к Vigil или Vigil.app]
# Браузер запускается с пустым временным профилем, сам открывает каждую свою страницу на двух языках и в двух
# размерах окна и записывает поломки. Настоящие вкладки и настройки не трогаются.
set -eu
cd "$(dirname "$0")/.."
APP="${1:-dist/Vigil.app}"
[ -d "$APP" ] && APP="$APP/Contents/MacOS/Vigil"
TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT
VIGIL_DATA="$TMP/data" VIGIL_SELFTEST="$TMP/report.json" "$APP" >"$TMP/log" 2>&1 &
PID=$!
N=0
while kill -0 $PID 2>/dev/null; do
  N=$((N + 1))
  if [ $N -gt 120 ]; then kill $PID; echo "Vigil не закончил проверку за две минуты"; tail -5 "$TMP/log"; exit 1; fi
  sleep 1
done
[ -f "$TMP/report.json" ] || { echo "Отчёта нет: Vigil закрылся раньше"; tail -20 "$TMP/log"; exit 1; }
cat "$TMP/report.json"
echo
grep -q '"bad": 0' "$TMP/report.json"
