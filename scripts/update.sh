#!/bin/sh
# Закрывает Vigil, ставит новую сборку из папки new и запускает её. Прежняя остаётся как Vigil-old.app.
# Если новая не встала или не проходит проверку, на место возвращается прежняя.
cd "$(dirname "$0")" || exit 1
[ -d new/Vigil.app ] || { echo "Новой сборки нет, запускаю текущую."; open Vigil.app; exit; }
[ -x new/Vigil.app/Contents/MacOS/Vigil ] && codesign --verify --deep --strict new/Vigil.app || { echo "Новая сборка повреждена. Ничего не изменено."; exit 1; }
run() { pgrep -f "$PWD/Vigil.app/Contents/MacOS/Vigil" >/dev/null; }
run && osascript -e 'tell application id "app.vigil.browser" to quit'
n=0; while run; do n=$((n + 1)); [ $n -gt 20 ] && { echo "Vigil не закрылся. Закройте его через Cmd+Q и повторите."; exit 1; }; sleep 0.5; done
# Запасная копия удаляется, только когда есть чем её заменить.
if [ -d Vigil.app ]; then
  rm -rf Vigil-old.app && mv Vigil.app Vigil-old.app || { echo "Не удалось убрать прежнюю версию. Запускаю то, что есть."; [ -d Vigil.app ] && open Vigil.app; exit 1; }
fi
if ! mv new/Vigil.app Vigil.app; then
  echo "Новая версия не встала, возвращаю прежнюю."
  rm -rf Vigil.app; [ -d Vigil-old.app ] && mv Vigil-old.app Vigil.app && open Vigil.app
  exit 1
fi
rmdir new 2>/dev/null
open Vigil.app && echo "Готово, новая версия запущена. Прежняя лежит рядом: Vigil-old.app."
