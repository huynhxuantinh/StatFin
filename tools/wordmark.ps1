# Export both supplied wordmarks as premultiplied BGRA for the native panel.
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
$dir = Join-Path $PSScriptRoot '..\packaging'
foreach ($variant in @(@('StatFin.png','StatFin.bgra'),@('StatFin-Light.png','StatFinLight.bgra'))) {
    $src = [Drawing.Bitmap]::new((Join-Path $dir $variant[0]))
    $fmt = [Drawing.Imaging.PixelFormat]::Format32bppPArgb
    $bmp = [Drawing.Bitmap]::new(660,192,$fmt)
    $g = [Drawing.Graphics]::FromImage($bmp)
    try {
        $g.InterpolationMode = 'HighQualityBicubic'
        $g.PixelOffsetMode = 'HighQuality'
        $rect = [Drawing.Rectangle]::new(0,0,660,192)
        $g.DrawImage($src,$rect)
        $data = $bmp.LockBits($rect,'ReadOnly',$fmt)
        try {
            $bytes = [byte[]]::new($data.Stride * $bmp.Height)
            [Runtime.InteropServices.Marshal]::Copy($data.Scan0,$bytes,0,$bytes.Length)
            [IO.File]::WriteAllBytes((Join-Path $dir $variant[1]),$bytes)
        } finally { $bmp.UnlockBits($data) }
    } finally { $g.Dispose(); $bmp.Dispose(); $src.Dispose() }
}
