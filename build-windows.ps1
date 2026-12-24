$ErrorActionPreference = 'Stop'
$src = $PSScriptRoot
$outExe = Join-Path $src '天堂-JMComic3-RS-v2.1.12-windows-x64.exe'

subst Q: /D 2>$null | Out-Null
subst Q: $src
try {
    $env:HTTPS_PROXY = 'http://127.0.0.1:7877'
    $env:HTTP_PROXY = 'http://127.0.0.1:7877'
    Set-Location 'Q:\src-tauri'
    cargo build --release
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    Copy-Item 'Q:\target\release\jmcomic3-rs.exe' $outExe -Force
    $item = Get-Item $outExe
    Write-Host ("Windows build succeeded: {0} ({1:N2} MB)" -f $item.FullName, ($item.Length / 1MB))
} finally {
    Set-Location $src
    subst Q: /D 2>$null | Out-Null
}
