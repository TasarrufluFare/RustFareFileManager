# Gezgin Fare sürümü yayımlar (ADR 0014): sürüm numarasını yazar, kurulum dosyasını üretir, SHA-256 özetini çıkarır,
# commit + v<sürüm> etiketi + push yapar ve GitHub Release'i (kurulum dosyası + .sha256) oluşturur.
# Uygulamadaki güncelleme denetimi bu Release'i okur.
#
# Kullanım:  powershell -ExecutionPolicy Bypass -File .\release.ps1 0.2.0 [-Notes "Yenilikler..."]
# Gerekenler: temiz çalışma ağacı, `gh auth login` yapılmış GitHub CLI, kapalı Gezgin Fare (exe kilitli olmasın).
param(
    [Parameter(Mandatory = $true, Position = 0)][string]$Version,
    [string]$Notes = ""
)
$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot

if ($Version -notmatch '^\d+\.\d+\.\d+$') { throw "Sürüm 1.2.3 biçiminde olmalı (verilen: $Version)." }
if (git status --porcelain) { throw "Çalışma ağacında commit edilmemiş değişiklik var; önce commit edin." }
gh auth status *> $null
if ($LASTEXITCODE -ne 0) { throw "GitHub CLI'da oturum yok: gh auth login" }
if (git tag --list "v$Version") { throw "v$Version etiketi zaten var." }
if (Get-Process rustfare -ErrorAction SilentlyContinue) { throw "Gezgin Fare açık; derleme exe'yi değiştiremez. Önce kapatın." }

# 1. Sürüm numarası (BOM'suz UTF-8; Cargo.lock derlemede kendiliğinden güncellenir)
$utf8 = New-Object System.Text.UTF8Encoding $false
foreach ($f in 'Cargo.toml', 'installer\Cargo.toml') {
    $p = Join-Path $PSScriptRoot $f
    $t = [IO.File]::ReadAllText($p) -replace '(?m)^version = "[^"]+"', "version = `"$Version`""
    [IO.File]::WriteAllText($p, $t, $utf8)
}

# 2. Kurulum dosyası ve özeti
powershell -NoProfile -ExecutionPolicy Bypass -File .\build_setup.ps1
if ($LASTEXITCODE -ne 0) { throw "Kurulum dosyası üretilemedi." }
$exe = "dist\GezginFare-Setup-$Version.exe"
if (-not (Test-Path $exe)) { throw "$exe bulunamadı." }
$hash = (Get-FileHash $exe -Algorithm SHA256).Hash.ToLower()
[IO.File]::WriteAllText((Join-Path $PSScriptRoot "$exe.sha256"), "$hash  GezginFare-Setup-$Version.exe`n", $utf8)
Write-Host "SHA-256: $hash" -ForegroundColor Cyan

# 3. Commit, etiket, push
git add Cargo.toml Cargo.lock installer\Cargo.toml
git commit -m "release: $Version"
git tag -a "v$Version" -m "Gezgin Fare $Version"
git push origin HEAD --follow-tags
if ($LASTEXITCODE -ne 0) { throw "Push başarısız." }

# 4. GitHub Release
if (-not $Notes) { $Notes = "Gezgin Fare $Version" }
$Notes += "`n`nSHA-256 (GezginFare-Setup-$Version.exe): ``$hash``"
gh release create "v$Version" $exe "$exe.sha256" --title "Gezgin Fare $Version" --notes $Notes
if ($LASTEXITCODE -ne 0) { throw "GitHub Release oluşturulamadı." }
Write-Host "Yayımlandı: v$Version" -ForegroundColor Green
