# Проверяет установщик на настоящей Windows под текущим пользователем: установка, обновление, удаление, очистка.
# Запускать в чистой среде (виртуальная машина, Windows Sandbox, CI): папка %APPDATA%\Vigil будет перезаписана.
param([Parameter(Mandatory)][string]$Setup, [switch]$Clean, [switch]$Signed)
$ErrorActionPreference = 'Stop'
$data = "$env:APPDATA\Vigil"; $app = "$env:LOCALAPPDATA\Programs\Vigil"
$key = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Vigil'
if (-not $Clean -and ((Test-Path $data) -or (Test-Path $app))) { throw 'Здесь уже есть Vigil или его данные. Запустите в чистой среде или с -Clean, если их не жалко' }
Remove-Item $data, $app -Recurse -Force -ErrorAction SilentlyContinue
$bad = 0
function Check($what, $ok) { if ($ok) { "OK   $what" } else { "FAIL $what"; $script:bad++ } }
function Run($file, $arguments) { (Start-Process $file $arguments -Wait -PassThru).ExitCode }
function Sum { (Get-ChildItem $data -Recurse -File | Where-Object FullName -notlike '*\profile\*' | Sort-Object FullName | Get-FileHash).Hash -join '' }
function Uninstall($arguments) {
    # Деинсталлятор копирует себя во временную папку и возвращается сразу, поэтому ждём исчезновения записи.
    Start-Process "$app\Uninstall.exe" $arguments
    foreach ($i in 1..60) { if (-not (Test-Path "$app\Vigil.exe") -and -not (Test-Path $key)) { break }; Start-Sleep -Milliseconds 500 }
    Start-Sleep 2
}

Check 'чистая установка без вопросов' ((Run $Setup '/S') -eq 0)
Check 'файлы на месте' ((Test-Path "$app\Vigil.exe") -and (Test-Path "$app\licenses\rust-libraries.txt"))
Check 'запись в списке программ' ((Get-ItemProperty $key).InstallLocation -eq $app)
Check 'ярлык в меню «Пуск»' (Test-Path "$env:APPDATA\Microsoft\Windows\Start Menu\Programs\Vigil.lnk")
if ($Signed) { foreach ($f in $Setup, "$app\Vigil.exe", "$app\Uninstall.exe") { Check "подпись $(Split-Path $f -Leaf)" ((Get-AuthenticodeSignature $f).Status -eq 'Valid') } }

$runtime = 'HKLM:\SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}', 'HKCU:\Software\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}'
Check 'WebView2 Runtime есть' ([bool]($runtime | Where-Object { (Get-ItemProperty $_ -ErrorAction SilentlyContinue).pv }))

# Первый запуск и обычное закрытие
$p = Start-Process "$app\Vigil.exe" -PassThru
Start-Sleep 12
Check 'Vigil запустился и работает' (-not $p.HasExited)
Check 'помощник закрывает открытый Vigil' ((Run $Setup '/S') -eq 0 -and $p.WaitForExit(5000))
Check 'движков после выхода не осталось' (-not (Get-Process whisper-server, llama-server -ErrorAction SilentlyContinue))
Check 'настройки записались' (Test-Path "$data\settings.json")

# Данные 0.9.0 должны пережить обновление и первый запуск
Remove-Item $data -Recurse -Force
New-Item -ItemType Directory "$data\ai\models" -Force | Out-Null
$old = '{"version":9,"general":{"bookmarks":[{"title":"A","url":"https://a.example/"}]},"news":{"games":[{"id":"g730","name":"CS","steam":730,"source":"steam:730","interests":[{"kind":"weapon","name":"AWP","also":[]}]}]},"perf":{"profiles":[{"id":"p0","name":"Турнир","path":"C:\\g.exe"}]}}'
[IO.File]::WriteAllText("$data\settings.json", $old)
[IO.File]::WriteAllText("$data\history.json", '[{"title":"H","url":"https://h.example/","time":1798600000}]')
[IO.File]::WriteAllBytes("$data\ai\models\my.gguf", [byte[]]::new(1MB))
$before = Sum
Check 'обновление поверх данных 0.9.0' ((Run $Setup '/S') -eq 0)
Check 'установщик не тронул данные' ((Sum) -eq $before)
$p = Start-Process "$app\Vigil.exe" -PassThru; Start-Sleep 12
Run $Setup '/S' | Out-Null
$s = Get-Content "$data\settings.json" -Raw -Encoding UTF8 | ConvertFrom-Json
Check 'закладки, игры и профили после запуска' ($s.general.bookmarks[0].title -eq 'A' -and $s.news.games[0].interests[0].name -eq 'AWP' -and $s.perf.profiles[0].name -eq 'Турнир')
Check 'история и модель целы' ((Get-Content "$data\history.json" -Raw) -match 'h.example' -and (Test-Path "$data\ai\models\my.gguf"))

$before = Sum
Uninstall '/S'
Check 'удаление убрало программу' (-not (Test-Path "$app\Vigil.exe") -and -not (Test-Path $key))
Check 'данные остались' ((Sum) -eq $before)
Run $Setup '/S' | Out-Null
Uninstall '/S /PURGE'
Check 'полная очистка удалила данные' (-not (Test-Path $data))
if ($bad) { throw "Не прошло проверок: $bad" }
'Все проверки установщика прошли'
