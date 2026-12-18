# Gezgin Fare kurulum dosyasını (dist\GezginFare-Setup-<sürüm>.exe) üretir.
# Kullanım:  powershell -ExecutionPolicy Bypass -File .\build_setup.ps1
$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot

$version = (Select-String -Path Cargo.toml -Pattern '^version\s*=\s*"(.+)"' | Select-Object -First 1).Matches[0].Groups[1].Value
Write-Host "Gezgin Fare $version derleniyor..." -ForegroundColor Cyan
# CARGO_TARGET_DIR verilmişse (ör. açık bir Gezgin Fare exe'yi kilitlediğinde) o klasör kullanılır.
$td = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { "target" }

# 1) Uygulama
cargo build --release -p rustfare
if ($LASTEXITCODE -ne 0) { throw "Uygulama derlenemedi" }

# 2) Uygulamayı sıkıştırıp kurulum programının içine koy
New-Item -ItemType Directory -Force installer\payload | Out-Null
Compress-Archive -Path "$td\release\rustfare.exe" -DestinationPath installer\payload\rustfare.zip -CompressionLevel Optimal -Force

# 3) Kurulum programı
$env:RUSTFARE_VERSION = $version
cargo build --release -p rustfare-setup
if ($LASTEXITCODE -ne 0) { throw "Kurulum programı derlenemedi" }

# 4) Çıktı
New-Item -ItemType Directory -Force dist | Out-Null
$out = "dist\GezginFare-Setup-$version.exe"
# Eski adla üretilmiş kurulum dosyası artık geçersiz
Remove-Item "dist\RustFare-Setup-$version.exe" -ErrorAction SilentlyContinue
Copy-Item "$td\release\rustfare-setup.exe" $out -Force
$size = [math]::Round((Get-Item $out).Length / 1MB, 1)
Write-Host "Hazır: $out ($size MB)" -ForegroundColor Green
