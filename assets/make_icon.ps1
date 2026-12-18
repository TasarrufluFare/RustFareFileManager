# Gezgin Fare simgesini (rustfare.ico + pencere simgesi icon_64.rgba) üretir.
# Kullanım: powershell -ExecutionPolicy Bypass -File assets\make_icon.ps1
Add-Type -AssemblyName System.Drawing
$dir = Split-Path -Parent $MyInvocation.MyCommand.Path

function New-RoundRectPath([float]$x, [float]$y, [float]$w, [float]$h, [float]$r) {
    $p = New-Object Drawing.Drawing2D.GraphicsPath
    $d = $r * 2
    $p.AddArc($x, $y, $d, $d, 180, 90)
    $p.AddArc($x + $w - $d, $y, $d, $d, 270, 90)
    $p.AddArc($x + $w - $d, $y + $h - $d, $d, $d, 0, 90)
    $p.AddArc($x, $y + $h - $d, $d, $d, 90, 90)
    $p.CloseFigure()
    return $p
}

function New-Icon([int]$S) {
    $bmp = New-Object Drawing.Bitmap $S, $S, ([Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $g = [Drawing.Graphics]::FromImage($bmp)
    $g.SmoothingMode = 'AntiAlias'
    $g.TextRenderingHint = 'AntiAliasGridFit'
    $g.Clear([Drawing.Color]::Transparent)
    $k = $S / 256.0
    function Col($a,$r,$gg,$b){ [Drawing.Color]::FromArgb($a,$r,$gg,$b) }
    function Glow($path, [int]$layers, [float]$maxW, $r, $gg, $b, [int]$alpha) {
        # Neon: genişleyen, giderek saydamlaşan çizgilerle yumuşak ışıma
        for ($n = $layers; $n -ge 1; $n--) {
            $pen = New-Object Drawing.Pen (Col ([int]($alpha * (1 - $n / ($layers + 1)) / 2.2)) $r $gg $b), ($maxW * $n / $layers)
            $pen.LineJoin = 'Round'
            $g.DrawPath($pen, $path)
        }
    }
    # Minimalist klasör: tek parça silüet, koyu modern kırmızı, hafif neon kenar
    # Diğer Windows simgeleri gibi tuvali neredeyse tamamen doldurur (~%94 genişlik).
    # Küçük boyutlarda ışıma kenarı kırpmasın diye pay biraz daha büyük.
    $m = $(if ($S -le 32) { 10 } else { 8 })
    $x0 = $m*$k; $x1 = (256-$m)*$k; $y0 = 30*$k; $yb = 62*$k; $y1 = 228*$k
    $tw = 104*$k; $r = 24*$k; $rt = 16*$k
    $fp = New-Object Drawing.Drawing2D.GraphicsPath
    $fp.AddArc($x0, $y0, 2*$rt, 2*$rt, 180, 90)                       # sekme sol üst
    $fp.AddLine($x0+$rt, $y0, $x0+$tw-$rt, $y0)
    $fp.AddArc($x0+$tw-2*$rt, $y0, 2*$rt, 2*$rt, 270, 90)             # sekme sağ üst
    $fp.AddLine($x0+$tw, $y0+$rt, $x0+$tw, $yb-4*$k)
    $fp.AddArc($x0+$tw, $yb-4*$k, 8*$k, 8*$k, 180, 90)                # iç köşe
    $fp.AddLine($x0+$tw+4*$k, $yb, $x1-$r, $yb)
    $fp.AddArc($x1-2*$r, $yb, 2*$r, 2*$r, 270, 90)                    # gövde sağ üst
    $fp.AddLine($x1, $yb+$r, $x1, $y1-$r)
    $fp.AddArc($x1-2*$r, $y1-2*$r, 2*$r, 2*$r, 0, 90)                 # sağ alt
    $fp.AddLine($x1-$r, $y1, $x0+$r, $y1)
    $fp.AddArc($x0, $y1-2*$r, 2*$r, 2*$r, 90, 90)                     # sol alt
    $fp.AddLine($x0, $y1-$r, $x0, $y0+$rt)
    $fp.CloseFigure()
    $rect = New-Object Drawing.RectangleF ($x0, $y0, ($x1-$x0), ($y1-$y0))
    $fill = New-Object Drawing.Drawing2D.LinearGradientBrush $rect, (Col 255 200 26 56), (Col 255 88 8 28), 90
    Glow $fp 7 ([float]([Math]::Min(16*$k, 2*$m*$k))) 255 40 80 130
    $g.FillPath($fill, $fp)
    # Gövde üst kenarı boyunca ince açık çizgi (derinlik)
    $hi = New-Object Drawing.Pen (Col 70 255 200 210), ([float]([Math]::Max(1, 2*$k)))
    $g.DrawLine($hi, ($x0+$tw+10*$k), ($yb+7*$k), ($x1-$r), ($yb+7*$k))
    # Neon kenar
    $edge = New-Object Drawing.Pen (Col 255 255 84 112), ([float]([Math]::Max(1.2, 3.2*$k)))
    $edge.LineJoin = 'Round'
    $g.DrawPath($edge, $fp)
    $g.Dispose()
    return $bmp
}

# ICO: PNG sıkıştırılmış girdiler (Windows Vista ve sonrası)
$sizes = 256, 128, 64, 48, 32, 24, 16
$pngs = @()
foreach ($s in $sizes) {
    $b = New-Icon $s
    $ms = New-Object IO.MemoryStream
    $b.Save($ms, [Drawing.Imaging.ImageFormat]::Png)
    $pngs += , $ms.ToArray()
    if ($s -eq 256) { $b.Save((Join-Path $dir 'icon_256.png'), [Drawing.Imaging.ImageFormat]::Png) }
    if ($s -eq 64) {
        # Pencere simgesi için ham RGBA
        $data = New-Object byte[] (64 * 64 * 4)
        $i = 0
        for ($y = 0; $y -lt 64; $y++) { for ($x = 0; $x -lt 64; $x++) {
            $c = $b.GetPixel($x, $y)
            $data[$i] = $c.R; $data[$i+1] = $c.G; $data[$i+2] = $c.B; $data[$i+3] = $c.A; $i += 4
        } }
        [IO.File]::WriteAllBytes((Join-Path $dir 'icon_64.rgba'), $data)
    }
    $b.Dispose()
}
$out = New-Object IO.MemoryStream
$w = New-Object IO.BinaryWriter $out
$w.Write([UInt16]0); $w.Write([UInt16]1); $w.Write([UInt16]$sizes.Count)
$offset = 6 + 16 * $sizes.Count
for ($n = 0; $n -lt $sizes.Count; $n++) {
    $s = $sizes[$n]
    $w.Write([byte]($(if ($s -ge 256) { 0 } else { $s })))
    $w.Write([byte]($(if ($s -ge 256) { 0 } else { $s })))
    $w.Write([byte]0); $w.Write([byte]0)
    $w.Write([UInt16]1); $w.Write([UInt16]32)
    $w.Write([UInt32]$pngs[$n].Length); $w.Write([UInt32]$offset)
    $offset += $pngs[$n].Length
}
foreach ($p in $pngs) { $w.Write($p) }
$w.Flush()
[IO.File]::WriteAllBytes((Join-Path $dir 'rustfare.ico'), $out.ToArray())
"rustfare.ico oluşturuldu ($($out.Length) bayt)"
