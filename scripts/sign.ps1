# Подписывает файл и проверяет подпись. Сертификат приходит из секретов CI через окружение.
# С -Required отсутствие сертификата или плохая подпись останавливают выпуск.
param([Parameter(Mandatory)][string]$File, [switch]$Required)
$ErrorActionPreference = 'Stop'
if (-not (Test-Path $File)) { throw "Нет файла $File" }
if (-not $env:CERT_PFX) {
    if ($Required) { throw 'Публичный выпуск без подписи запрещён: задайте секреты WINDOWS_CERT_PFX и WINDOWS_CERT_PASSWORD' }
    Write-Warning 'Сертификата нет: сборка останется неподписанной и годится только для проверки'
    exit 0
}
$pfx = Join-Path ([IO.Path]::GetTempPath()) "$([Guid]::NewGuid()).pfx"
$cert = $null
try {
    [IO.File]::WriteAllBytes($pfx, [Convert]::FromBase64String($env:CERT_PFX))
    $password = if ($env:CERT_PASSWORD) { ConvertTo-SecureString $env:CERT_PASSWORD -AsPlainText -Force } else { [Security.SecureString]::new() }
    $cert = Import-PfxCertificate -FilePath $pfx -CertStoreLocation Cert:\CurrentUser\My -Password $password
    $r = Set-AuthenticodeSignature -FilePath $File -Certificate $cert -HashAlgorithm SHA256 -TimestampServer 'http://timestamp.digicert.com'
    if ($r.Status -ne 'Valid') { throw "Подпись не принята: $($r.StatusMessage)" }
    $s = Get-AuthenticodeSignature $File
    if ($s.Status -ne 'Valid' -or -not $s.TimeStamperCertificate) { throw "Проверка подписи не прошла: $($s.Status)" }
    Write-Host "Подписано: $($s.SignerCertificate.Subject)"
} finally {
    Remove-Item $pfx -Force -ErrorAction SilentlyContinue
    if ($cert) { Remove-Item "Cert:\CurrentUser\My\$($cert.Thumbprint)" -Force -ErrorAction SilentlyContinue }
}
