# Runner-only Qt offscreen fixture fonts. Never install or redistribute fonts,
# write into the Windows/Qt installation, or use this in packaging.
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
if (-not $IsWindows -or -not $env:RUNNER_TEMP -or -not $env:SystemRoot) {
    throw 'Windows CI runner and explicit temp directory required'
}
$systemFonts = Get-Item -LiteralPath (Join-Path $env:SystemRoot 'Fonts')
if (-not $systemFonts.PSIsContainer -or ($systemFonts.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
    throw 'Windows system font directory unavailable or redirected'
}
$temp = Get-Item -LiteralPath $env:RUNNER_TEMP
if (-not $temp.PSIsContainer -or ($temp.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
    throw 'Runner temp directory unavailable or redirected'
}
$target = Join-Path $temp.FullName ('gitdock-offscreen-fonts-' + [Guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $target | Out-Null
# Bounded candidates from the local installed system only. No family is a
# requirement of the design; actual rendered glyph runs decide adequacy.
$latin = @('segoeui.ttf','segoeuib.ttf','segoeuisl.ttf','segoeuii.ttf','arial.ttf','arialbd.ttf','ariali.ttf','consola.ttf','consolab.ttf','cour.ttf','courbd.ttf')
$cjk = @('msyh.ttc','msyhbd.ttc','msyhl.ttc','simsun.ttc','simsunb.ttf','simhei.ttf','simkai.ttf','simfang.ttf',
         'Deng.ttf','Dengb.ttf','Dengl.ttf','msjh.ttc','msjhbd.ttc','msjhl.ttc',
         'NotoSansCJK-Regular.ttc','NotoSansCJK-Bold.ttc','NotoSansSC-Regular.ttf','NotoSansSC-Bold.ttf')
$copiedLatin = 0
$copiedCjk = 0
foreach ($name in ($latin + $cjk)) {
    $sourcePath = Join-Path $systemFonts.FullName $name
    if (-not (Test-Path -LiteralPath $sourcePath)) { continue }
    $source = Get-Item -LiteralPath $sourcePath
    if ($source.PSIsContainer -or ($source.Attributes -band [IO.FileAttributes]::ReparsePoint) -or
        $source.Length -le 0 -or $source.Length -gt 128MB -or $source.DirectoryName -ine $systemFonts.FullName -or $source.Name -ine $name) {
        throw "Refused unexpected installed font entry: $name"
    }
    $dest = Join-Path $target $name
    $before = (Get-FileHash -LiteralPath $source.FullName -Algorithm SHA256).Hash
    [IO.File]::Copy($source.FullName, $dest, $false)
    $after = Get-Item -LiteralPath $dest
    if ($after.Length -ne $source.Length -or ($after.Attributes -band [IO.FileAttributes]::ReparsePoint) -or
        (Get-FileHash -LiteralPath $dest -Algorithm SHA256).Hash -ne $before -or
        (Get-FileHash -LiteralPath $source.FullName -Algorithm SHA256).Hash -ne $before) {
        throw "Installed font copy verification failed: $name"
    }
    if ($latin -contains $name) { $copiedLatin++ } else { $copiedCjk++ }
    Write-Host "Qt offscreen font input (local installed file): $name, SHA256 $before"
}
if ($copiedLatin -eq 0 -or $copiedCjk -eq 0) {
    throw 'Installed Latin/CJK font candidates unavailable; refusing unreadable source captures'
}
Write-Host "Qt offscreen font candidates: Latin $copiedLatin, CJK $copiedCjk. Actual glyph coverage must still pass in Qt."
# Sole pipeline output, consumed by the isolated desktop test step.
Write-Output $target
