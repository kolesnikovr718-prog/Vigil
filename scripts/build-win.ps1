# Проверяет и собирает Vigil на Windows. Запуск из корня проекта:
#   powershell -ExecutionPolicy Bypass -File scripts\build-win.ps1            тесты, сборка, папка dist\Vigil
#   ... -SkipTests     только сборка
#   ... -UiTest        ещё и открыть все страницы и найти поломки (отдельный временный профиль)
param([switch]$SkipTests, [switch]$UiTest)
$ErrorActionPreference = 'Stop'
Set-Location (Join-Path $PSScriptRoot '..')
if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    throw 'Нет Rust. Поставьте его с https://rustup.rs и Visual Studio Build Tools с пунктом «Разработка классических приложений на C++», потом откройте новый терминал.'
}
if (-not $SkipTests) {
    cargo test --locked
    if ($LASTEXITCODE) { throw 'Тесты не прошли' }
}
# Откуда Vigil берёт обновления и каким открытым ключом проверяет их подпись.
if (-not $env:VIGIL_UPDATE_URL) { $env:VIGIL_UPDATE_URL = 'https://github.com/kolesnikovr718-prog/Vigil/releases/latest/download/update.json' }
if (-not $env:VIGIL_UPDATE_KEY) { $env:VIGIL_UPDATE_KEY = '5fdcb792df709126f024079d476c1f57d727b164701c041c8bc32be6bea04abf' }
cargo build --release --locked
if ($LASTEXITCODE) { throw 'Сборка не удалась' }
$out = 'dist\Vigil'
New-Item -ItemType Directory -Force $out | Out-Null
$target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { 'target' }
Copy-Item (Join-Path $target 'release\vigil.exe') "$out\Vigil.exe" -Force
Copy-Item README.md, CHANGELOG.md $out -Force
Copy-Item licenses $out -Recurse -Force
Write-Host "Готово: $((Resolve-Path $out).Path)\Vigil.exe"
if ($UiTest) {
    $tmp = Join-Path ([IO.Path]::GetTempPath()) ("vigil-ui-" + [guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory $tmp | Out-Null
    $report = Join-Path $tmp 'report.json'
    $env:VIGIL_DATA = Join-Path $tmp 'data'
    $env:VIGIL_SELFTEST = $report
    try {
        $p = Start-Process "$out\Vigil.exe" -PassThru
        if (-not $p.WaitForExit(120000)) { $p.Kill(); throw 'Vigil не закончил проверку за две минуты' }
    } finally {
        Remove-Item Env:VIGIL_DATA, Env:VIGIL_SELFTEST
    }
    if (-not (Test-Path $report)) { throw "Отчёта нет, посмотрите папку $tmp" }
    Get-Content $report -Encoding UTF8
}
