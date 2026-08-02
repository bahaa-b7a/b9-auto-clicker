# tools/make-icon.ps1 — generates src/B9/icon.ico (multi-size, PNG-compressed frames)
#
# Design language borrowed from the reference: a double rounded-square frame
# (thick outer stroke, dark gap, thinner inner stroke), a single glyph centred
# inside, and a small mark breaking out of the lower-left corner. Here that mark
# is a cursor arrow, which says "clicker" rather than "generic app".
#
# Detail is dropped as the icon shrinks: below 32 px the inner frame and the
# cursor collapse into noise, so those sizes get a single frame and the glyph only.
Add-Type -AssemblyName System.Drawing

$out = Join-Path $PSScriptRoot '..\src\B9\icon.ico'
$sizes = @(16, 24, 32, 48, 64, 128, 256)

$fontName = 'Segoe UI'
if (-not ([System.Drawing.FontFamily]::Families | Where-Object { $_.Name -eq $fontName })) { $fontName = 'Arial' }

$Cyan = [System.Drawing.Color]::FromArgb(255, 0, 229, 200)
$Pink = [System.Drawing.Color]::FromArgb(255, 255, 63, 180)
$Dark = [System.Drawing.Color]::FromArgb(255, 9, 12, 18)

function New-RoundRectPath([single]$x, [single]$y, [single]$w, [single]$h, [single]$r) {
    $p = New-Object System.Drawing.Drawing2D.GraphicsPath
    if ($r -lt 0.5) { $r = 0.5 }
    $d = $r * 2
    if ($d -gt $w) { $d = $w }
    if ($d -gt $h) { $d = $h }
    $p.AddArc($x, $y, $d, $d, 180, 90)
    $p.AddArc($x + $w - $d, $y, $d, $d, 270, 90)
    $p.AddArc($x + $w - $d, $y + $h - $d, $d, $d, 0, 90)
    $p.AddArc($x, $y + $h - $d, $d, $d, 90, 90)
    $p.CloseFigure()
    return $p
}

function New-CursorPath([single]$tipX, [single]$tipY, [single]$scale) {
    # classic arrow pointer, tip at the top-left of its own box
    $pts = @(
        @(0, 0), @(0, 74), @(20, 56), @(33, 88), @(48, 82), @(35, 51), @(58, 47)
    )
    $p = New-Object System.Drawing.Drawing2D.GraphicsPath
    $arr = New-Object 'System.Drawing.PointF[]' $pts.Count
    for ($i = 0; $i -lt $pts.Count; $i++) {
        $arr[$i] = New-Object System.Drawing.PointF(($tipX + $pts[$i][0] * $scale), ($tipY + $pts[$i][1] * $scale))
    }
    $p.AddPolygon($arr)
    return $p
}

function New-Frame([int]$s) {
    $bmp = New-Object System.Drawing.Bitmap($s, $s, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.SmoothingMode = 'AntiAlias'
    $g.TextRenderingHint = 'AntiAliasGridFit'
    $g.Clear([System.Drawing.Color]::Transparent)

    $f = $s / 256.0
    # detail levels: 2 = double frame + cursor, 1 = single frame, 0 = bare glyph
    $level = if ($s -ge 32) { 2 } elseif ($s -ge 24) { 1 } else { 0 }

    if ($level -eq 0) {
        # 16 px: a frame plus a glyph is mush. Show only the numeral, as large as it goes.
        $emS = 250 * $f
        $gp = New-Object System.Drawing.Drawing2D.GraphicsPath
        $famS = New-Object System.Drawing.FontFamily($fontName)
        $fmtS = New-Object System.Drawing.StringFormat
        $fmtS.Alignment = 'Center'; $fmtS.LineAlignment = 'Center'
        $boxS = New-Object System.Drawing.RectangleF(0, 0, [single]$s, [single]$s)
        $gp.AddString('9', $famS, [int][System.Drawing.FontStyle]::Bold, $emS, $boxS, $fmtS)
        $bS = New-Object System.Drawing.SolidBrush($Cyan)
        $g.FillPath($bS, $gp)

        $g.Dispose()
        $msS = New-Object System.IO.MemoryStream
        $bmp.Save($msS, [System.Drawing.Imaging.ImageFormat]::Png)
        $bmp.Dispose()
        return , $msS.ToArray()
    }

    # ── outer frame ──
    $inset = 10 * $f
    $outerW = [Math]::Max(1.6, ($(if ($level -eq 2) { 17 } else { 22 })) * $f)
    $outer = New-RoundRectPath ($inset + $outerW / 2) ($inset + $outerW / 2) `
        ($s - 2 * $inset - $outerW) ($s - 2 * $inset - $outerW) (52 * $f)

    # dark plate so the icon reads on light backgrounds too
    $plate = New-Object System.Drawing.SolidBrush($Dark)
    $g.FillPath($plate, $outer)

    $penOuter = New-Object System.Drawing.Pen($Cyan, $outerW)
    $g.DrawPath($penOuter, $outer)

    # ── inner frame ──
    if ($level -eq 2) {
        $gap = 11 * $f
        $innerW = [Math]::Max(1.2, 11 * $f)
        $off = $inset + $outerW + $gap + $innerW / 2
        $inner = New-RoundRectPath $off $off ($s - 2 * $off) ($s - 2 * $off) (28 * $f)
        $penInner = New-Object System.Drawing.Pen(([System.Drawing.Color]::FromArgb(185, 0, 229, 200)), $innerW)
        $g.DrawPath($penInner, $inner)
    }

    # ── glyph ──
    $em = ($(if ($level -eq 2) { 168 } else { 175 })) * $f
    $glyph = New-Object System.Drawing.Drawing2D.GraphicsPath
    $fam = New-Object System.Drawing.FontFamily($fontName)
    $fmt = New-Object System.Drawing.StringFormat
    $fmt.Alignment = 'Center'
    $fmt.LineAlignment = 'Center'
    $shiftX = $(if ($level -eq 2) { 12 * $f } else { 0 })
    $shiftY = $(if ($level -eq 2) { -6 * $f } else { 0 })
    $box = New-Object System.Drawing.RectangleF($shiftX, $shiftY, [single]$s, [single]$s)
    $glyph.AddString('9', $fam, [int][System.Drawing.FontStyle]::Bold, $em, $box, $fmt)
    $brushGlyph = New-Object System.Drawing.SolidBrush($Cyan)
    $g.FillPath($brushGlyph, $glyph)

    # ── cursor breaking out of the lower-left corner ──
    if ($level -eq 2) {
        $cursor = New-CursorPath (16 * $f) (152 * $f) (0.62 * $f)
        # dark halo so it separates from the frame it overlaps
        $halo = New-Object System.Drawing.Pen($Dark, [Math]::Max(1.4, 14 * $f))
        $halo.LineJoin = 'Round'
        $g.DrawPath($halo, $cursor)
        $brushCursor = New-Object System.Drawing.SolidBrush($Pink)
        $g.FillPath($brushCursor, $cursor)
    }

    $g.Dispose()
    $ms = New-Object System.IO.MemoryStream
    $bmp.Save($ms, [System.Drawing.Imaging.ImageFormat]::Png)
    $bmp.Dispose()
    return , $ms.ToArray()
}

$frames = @()
foreach ($s in $sizes) { $frames += , (New-Frame $s) }

$fs = [System.IO.File]::Create($out)
$bw = New-Object System.IO.BinaryWriter($fs)
$bw.Write([UInt16]0); $bw.Write([UInt16]1); $bw.Write([UInt16]$sizes.Count)

$offset = 6 + (16 * $sizes.Count)
for ($n = 0; $n -lt $sizes.Count; $n++) {
    $s = $sizes[$n]; $data = $frames[$n]
    $dim = if ($s -ge 256) { 0 } else { $s }
    $bw.Write([Byte]$dim); $bw.Write([Byte]$dim); $bw.Write([Byte]0); $bw.Write([Byte]0)
    $bw.Write([UInt16]1); $bw.Write([UInt16]32)
    $bw.Write([UInt32]$data.Length); $bw.Write([UInt32]$offset)
    $offset += $data.Length
}
foreach ($data in $frames) { $bw.Write($data) }
$bw.Flush(); $bw.Close(); $fs.Close()

Write-Host "icon.ico written -> $out ($((Get-Item $out).Length) bytes, font: $fontName)"
