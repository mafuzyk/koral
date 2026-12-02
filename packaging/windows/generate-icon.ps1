# Regenerate the checked-in multi-resolution Windows icon from the official
# assets/koral.svg. Uses only Windows PowerShell 5.1 and the built-in WPF rasterizer.
# Run: powershell.exe -NoProfile -STA -File packaging/windows/generate-icon.ps1
[CmdletBinding()]
param(
    [string]$SvgPath,
    [string]$OutputPath
)
$ErrorActionPreference = 'Stop'
if (!$SvgPath) { $SvgPath = Join-Path $PSScriptRoot '../../assets/koral.svg' }
if (!$OutputPath) { $OutputPath = Join-Path $PSScriptRoot '../../assets/koral.ico' }
Add-Type -AssemblyName WindowsBase,PresentationCore
if ([Threading.Thread]::CurrentThread.ApartmentState -ne 'STA') {
    throw 'Run the icon generator in an STA Windows PowerShell process'
}
$culture = [Globalization.CultureInfo]::InvariantCulture
function Number([string]$s) { [double]::Parse($s, $culture) }
function AttributeNumber($element,[string]$name) { Number ($element.GetAttribute($name)) }
function Brush([string]$value,[double]$opacity) {
    if ($value -eq 'none') { return $null }
    if ($value -notmatch '^#[0-9a-fA-F]{6}$') { throw "Unsupported SVG color: $value" }
    $color = [Windows.Media.ColorConverter]::ConvertFromString($value)
    $brush = [Windows.Media.SolidColorBrush]::new($color)
    $brush.Opacity = $opacity
    $brush
}
[xml]$svg = Get-Content -LiteralPath $SvgPath -Raw
$root = $svg.DocumentElement
if ($root.LocalName -ne 'svg' -or $root.GetAttribute('viewBox') -ne '0 0 64 64') {
    throw 'Unexpected official SVG geometry'
}
# Fail on unsupported SVG syntax rather than silently generate a different logo.
$drawings = @(
    foreach ($element in $root.ChildNodes) {
        if ($element.NodeType -ne 'Element') { continue }
        $styles = @{}
        foreach ($pair in $element.GetAttribute('style').Split(';')) {
            if (!$pair.Trim()) { continue }
            $key,$value = $pair.Split(':',2)
            $key = $key.Trim()
            if ($key -notin 'fill','opacity','stroke','stroke-opacity','stroke-width','stroke-linecap','stroke-linejoin') {
                throw "Unsupported SVG style: $key"
            }
            $styles[$key] = $value.Trim()
        }
        switch ($element.LocalName) {
            'rect' {
                $allowed = 'style','x','y','width','height','rx','ry'
                $rect = [Windows.Rect]::new((AttributeNumber $element 'x'),(AttributeNumber $element 'y'),(AttributeNumber $element 'width'),(AttributeNumber $element 'height'))
                $geometry = [Windows.Media.RectangleGeometry]::new($rect,(AttributeNumber $element 'rx'),(AttributeNumber $element 'ry'))
            }
            'path' {
                $allowed = 'style','d'
                $path = $element.GetAttribute('d')
                if ($path -cmatch '[^0-9.,\s+\-MLHVCZ]') {
                    throw 'SVG path changed; review the WPF path conversion'
                }
                # SVG defaults to nonzero winding; WPF defaults to even-odd.
                $geometry = [Windows.Media.Geometry]::Parse("F1 $path")
            }
            default { throw "Unsupported SVG element: $($element.LocalName)" }
        }
        foreach ($attribute in $element.Attributes) {
            if ($attribute.Name -notin $allowed) { throw "Unsupported SVG attribute: $($attribute.Name)" }
        }
        $fill = Brush $(if ($styles.ContainsKey('fill')) {$styles.fill} else {'#000000'}) 1
        $pen = $null
        if ($styles.ContainsKey('stroke') -and $styles.stroke -ne 'none') {
            if ($styles['stroke-linecap'] -ne 'round' -or $styles['stroke-linejoin'] -ne 'round') {
                throw 'Unsupported SVG stroke geometry'
            }
            $stroke = Brush $styles.stroke $(if ($styles.ContainsKey('stroke-opacity')) { Number $styles['stroke-opacity'] } else { 1 })
            $pen = [Windows.Media.Pen]::new($stroke,(Number $styles['stroke-width']))
            $pen.StartLineCap = $pen.EndLineCap = [Windows.Media.PenLineCap]::Round
            $pen.LineJoin = [Windows.Media.PenLineJoin]::Round
        }
        [pscustomobject]@{
            Geometry=$geometry; Fill=$fill; Pen=$pen
            Opacity=$(if ($styles.ContainsKey('opacity')) {Number $styles.opacity} else {1})
        }
    }
)
function Render([int]$size) {
    $visual = [Windows.Media.DrawingVisual]::new()
    $context = $visual.RenderOpen()
    try {
        $context.PushTransform([Windows.Media.ScaleTransform]::new($size/64.0,$size/64.0))
        foreach ($drawing in $drawings) {
            $context.PushOpacity($drawing.Opacity)
            $context.DrawGeometry($drawing.Fill,$drawing.Pen,$drawing.Geometry)
            $context.Pop()
        }
        $context.Pop()
    } finally { $context.Close() }
    $image = [Windows.Media.Imaging.RenderTargetBitmap]::new($size,$size,96,96,[Windows.Media.PixelFormats]::Pbgra32)
    $image.Render($visual)
    $image
}
function EncodeDib($image,[int]$size) {
    # Standard 32-bit ICO DIB with straight BGRA, bottom-up rows, and an AND
    # mask (1 for fully transparent pixels). WPF renders premultiplied BGRA.
    $converted = [Windows.Media.Imaging.FormatConvertedBitmap]::new($image,[Windows.Media.PixelFormats]::Bgra32,$null,0)
    $pixels = New-Object byte[] ($size*$size*4)
    $converted.CopyPixels($pixels,$size*4,0)
    $maskStride = [int]([Math]::Ceiling($size/32.0)*4)
    $mask = New-Object byte[] ($maskStride*$size)
    $stream = [IO.MemoryStream]::new()
    $writer = [IO.BinaryWriter]::new($stream)
    try {
        $writer.Write([uint32]40)
        $writer.Write([int32]$size); $writer.Write([int32]($size*2))
        $writer.Write([uint16]1); $writer.Write([uint16]32)
        # BI_RGB, zero image size/resolution/palette fields.
        for ($i=0;$i -lt 6;$i++) { $writer.Write([uint32]0) }
        for ($row=$size-1;$row -ge 0;$row--) {
            $writer.Write($pixels,$row*$size*4,$size*4)
            for ($x=0;$x -lt $size;$x++) {
                if ($pixels[($row*$size+$x)*4+3] -eq 0) {
                    $index = ($size-1-$row)*$maskStride + [int][Math]::Floor($x/8)
                    $mask[$index] = $mask[$index] -bor (128 -shr ($x%8))
                }
            }
        }
        $writer.Write($mask)
        $writer.Flush()
        ,$stream.ToArray()
    } finally { $writer.Dispose(); $stream.Dispose() }
}
function EncodePng($image) {
    $encoder = [Windows.Media.Imaging.PngBitmapEncoder]::new()
    $encoder.Frames.Add([Windows.Media.Imaging.BitmapFrame]::Create($image))
    $stream = [IO.MemoryStream]::new()
    try { $encoder.Save($stream); ,$stream.ToArray() } finally { $stream.Dispose() }
}
$sizes = @(16,20,24,32,40,48,64,96,128,256)
$frames = @(
    foreach ($size in $sizes) {
        $image = Render $size
        $bytes = if ($size -eq 256) { EncodePng $image } else { EncodeDib $image $size }
        [pscustomobject]@{ Size=$size; Bytes=[byte[]]$bytes }
    }
)
$stream = [IO.MemoryStream]::new()
$writer = [IO.BinaryWriter]::new($stream)
try {
    $writer.Write([uint16]0); $writer.Write([uint16]1); $writer.Write([uint16]$frames.Count)
    $offset = 6+16*$frames.Count
    foreach ($frame in $frames) {
        $dimension = [byte]($frame.Size % 256)
        $writer.Write($dimension); $writer.Write($dimension)
        $writer.Write([byte]0); $writer.Write([byte]0)
        $writer.Write([uint16]1); $writer.Write([uint16]32)
        $writer.Write([uint32]$frame.Bytes.Length); $writer.Write([uint32]$offset)
        $offset += $frame.Bytes.Length
    }
    foreach ($frame in $frames) { $writer.Write($frame.Bytes) }
    $writer.Flush()
    [IO.File]::WriteAllBytes([IO.Path]::GetFullPath($OutputPath),$stream.ToArray())
} finally { $writer.Dispose(); $stream.Dispose() }
Get-FileHash -LiteralPath $OutputPath -Algorithm SHA256
