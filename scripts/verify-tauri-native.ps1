# Requires PowerShell 7. The pins describe the locally tested Windows payload.
param(
    [string]$NativeRoot = (Join-Path $PSScriptRoot '..\windows-tauri\native')
)

$ErrorActionPreference = 'Stop'
$pins = @{
    'libmpv-2.dll' = '5080e00cd114f3dfc0eb87f35068fec70afc8bfd6fc29dca4b79c874a42485ee'
    'qjs.exe' = '2aeabf0092c3262d6b2609824418f7dd7ed1f1df939f73b2b15645230cac0d77'
    'WebView2Loader.dll' = '86545b66cdb0603bc26b626fb9ad610cb6e71f28d468f5ea66df23b03dda96d5'
}

foreach ($name in $pins.Keys) {
    $path = Join-Path $NativeRoot $name
    if (-not (Test-Path -LiteralPath $path -PathType Leaf)) {
        throw "Missing native resource: $path"
    }
    if ((Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash -ne $pins[$name]) {
        throw "SHA-256 mismatch: $path"
    }
}

$tree = (Resolve-Path -LiteralPath (Join-Path $NativeRoot 'yt-dlp')).Path
$paths = [string[]]@(Get-ChildItem -LiteralPath $tree -File -Force -Recurse | ForEach-Object {
    [IO.Path]::GetRelativePath($tree, $_.FullName).Replace('\', '/')
})
if ($paths.Count -ne 140) {
    throw "Expected 140 yt-dlp payload files, found $($paths.Count) in $tree."
}
[Array]::Sort($paths, [StringComparer]::Ordinal)
$entries = foreach ($relative in $paths) {
    $hash = (Get-FileHash -LiteralPath (Join-Path $tree $relative) -Algorithm SHA256).Hash.ToLowerInvariant()
    "$hash *$relative"
}
$bytes = [Text.Encoding]::UTF8.GetBytes(($entries -join "`n"))
$digest = [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($bytes))
if ($digest -ne '42ce82d68aabf790b7b79820b49e25ddc3c1c553370c42a6eaa4ca246652ee1b') {
    throw "SHA-256 mismatch for the yt-dlp payload in $tree."
}
Write-Output "Verified 143 native Windows resources in $NativeRoot."
