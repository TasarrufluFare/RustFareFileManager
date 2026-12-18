param([int]$Runs = 5)
# Uçtan uca: uygulamayı başlat -> pencere görünür -> klasör içeriği görünür.
# Yalnızca testfiles\_bench\liste_10000 klasörü açılır; açılan Gezgin pencereleri kapatılır.
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
Add-Type @"
using System;
using System.Text;
using System.Runtime.InteropServices;
public class B {
  public delegate bool EnumProc(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc cb, IntPtr l);
  [DllImport("user32.dll")] public static extern int GetClassName(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern IntPtr PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
}
"@
$root = Split-Path $PSScriptRoot -Parent
$dir = Join-Path $root "testfiles\_bench\liste_10000"
$exe = Join-Path $root "target\release\rustfare.exe"
$sp = $env:TEMP
function Now { [DateTimeOffset]::Now.ToUnixTimeMilliseconds() }
function Cabinets {
  $l = New-Object System.Collections.ArrayList
  $cb = [B+EnumProc]{ param($h, $x)
    $sb = New-Object System.Text.StringBuilder 64
    [B]::GetClassName($h, $sb, 64) | Out-Null
    if ($sb.ToString() -eq "CabinetWClass" -and [B]::IsWindowVisible($h)) { [void]$l.Add($h) }
    $true }
  [B]::EnumWindows($cb, [IntPtr]::Zero) | Out-Null
  return ,$l
}
$res = @()
for ($r = 1; $r -le $Runs; $r++) {
  # --- RustFare
  $log = "$sp\rf_bench.log"; Remove-Item $log -ErrorAction SilentlyContinue
  $env:RUSTFARE_BENCH_LOG = $log; $env:RUSTFARE_BENCH_EXIT = "1"
  $t0 = Now
  $p = Start-Process -FilePath $exe -ArgumentList "`"$dir`"" -PassThru
  $win = $null
  while (-not $win -and ((Now) - $t0) -lt 15000) { $p.Refresh(); if ($p.MainWindowHandle -ne 0) { $win = (Now) - $t0 } else { Start-Sleep -Milliseconds 5 } }
  $p.WaitForExit(20000) | Out-Null
  Remove-Item Env:RUSTFARE_BENCH_LOG; Remove-Item Env:RUSTFARE_BENCH_EXIT
  $lines = Get-Content $log
  $ff = [int64](($lines | Where-Object { $_ -like "first_frame*" }) -split " ")[1] - $t0
  $it = [int64](($lines | Where-Object { $_ -like "items*" }) -split " ")[1] - $t0
  $res += [pscustomobject]@{ App = "RustFare"; Run = $r; Window_ms = $win; Content_ms = $it }
  Start-Sleep -Milliseconds 800

  # --- Windows Gezgini
  $before = Cabinets
  $t0 = Now
  Start-Process explorer.exe "`"$dir`""
  $h = $null
  while (-not $h -and ((Now) - $t0) -lt 15000) {
    foreach ($x in (Cabinets)) { if (-not $before.Contains($x)) { $h = $x } }
    if (-not $h) { Start-Sleep -Milliseconds 5 }
  }
  $win = (Now) - $t0
  $el = [System.Windows.Automation.AutomationElement]::FromHandle($h)
  $cond = New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::NameProperty, "dosya_00000.txt")
  $found = $null
  while (-not $found -and ((Now) - $t0) -lt 20000) {
    $found = $el.FindFirst([System.Windows.Automation.TreeScope]::Descendants, $cond)
  }
  $it = (Now) - $t0
  $res += [pscustomobject]@{ App = "Gezgin"; Run = $r; Window_ms = $win; Content_ms = $it }
  [B]::PostMessage($h, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null
  Start-Sleep -Milliseconds 1200
}
$res | Format-Table -AutoSize
foreach ($a in "RustFare", "Gezgin") {
  $w = ($res | Where-Object App -eq $a | Sort-Object Window_ms)[[int][Math]::Floor($Runs / 2)].Window_ms
  $c = ($res | Where-Object App -eq $a | Sort-Object Content_ms)[[int][Math]::Floor($Runs / 2)].Content_ms
  "MEDYAN $a : pencere $w ms, içerik $c ms"
}
