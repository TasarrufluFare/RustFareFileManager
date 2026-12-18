# Boştaki kaynak kullanımı: RustFare'i bir klasörde açar, oturmasını bekler,
# sonra fareye/klavyeye dokunmadan CPU % (tüm çekirdeklerin toplamına göre), RAM ve iş parçacığı sayısını ölçer.
# Kullanım: powershell -ExecutionPolicy Bypass -File bench\idle_bench.ps1 [-Settle 5] [-Seconds 10] [-Dir <klasör>]
param([int]$Settle = 5, [int]$Seconds = 10, [string]$Dir = "")
$root = Split-Path $PSScriptRoot -Parent
$exe = Join-Path $root "target\release\rustfare.exe"
if (-not $Dir) { $Dir = Join-Path $root "testfiles" }
$p = Start-Process -FilePath $exe -ArgumentList "--new-window", "`"$Dir`"" -PassThru
try {
  Start-Sleep -Seconds $Settle
  $p.Refresh(); $c0 = $p.TotalProcessorTime.TotalMilliseconds; $sw = [Diagnostics.Stopwatch]::StartNew()
  Start-Sleep -Seconds $Seconds
  $p.Refresh(); $c1 = $p.TotalProcessorTime.TotalMilliseconds; $ms = $sw.ElapsedMilliseconds
  $cpu = 100 * ($c1 - $c0) / ($ms * [Environment]::ProcessorCount)
  "idle_cpu_pct={0:N2} cpu_ms={1:N0} ws_mb={2:N1} private_mb={3:N1} threads={4}" -f $cpu, ($c1 - $c0), ($p.WorkingSet64 / 1MB), ($p.PrivateMemorySize64 / 1MB), $p.Threads.Count
} finally { Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue }
