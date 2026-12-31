# Считает SHA-256 окончательных файлов. Запускать только после подписи.
param([Parameter(Mandatory)][string]$Dir)
$ErrorActionPreference = 'Stop'
$lines = Get-ChildItem $Dir -File | Where-Object Name -ne 'SHA256SUMS' | Sort-Object Name | ForEach-Object {
    "$((Get-FileHash $_.FullName -Algorithm SHA256).Hash.ToLower())  $($_.Name)"
}
[IO.File]::WriteAllText((Join-Path (Resolve-Path $Dir) 'SHA256SUMS'), ($lines -join "`n") + "`n")
$lines
