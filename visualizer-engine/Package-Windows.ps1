param(
    [string]$OutputDirectory = (Join-Path $PSScriptRoot 'target/windows-portable'),
    [string]$FfmpegDirectory
)

$ErrorActionPreference = 'Stop'
$manifest = Join-Path $PSScriptRoot 'Cargo.toml'
$target = Join-Path $PSScriptRoot 'target'
$triple = 'x86_64-pc-windows-gnu'
if ($FfmpegDirectory) {
    $FfmpegDirectory = (Resolve-Path -LiteralPath $FfmpegDirectory).Path
    foreach ($name in 'ffmpeg.exe', 'ffprobe.exe') {
        if (!(Test-Path -LiteralPath (Join-Path $FfmpegDirectory $name) -PathType Leaf)) {
            throw "Missing $name in $FfmpegDirectory"
        }
    }
}

& cargo "+stable-$triple" build --release --locked --manifest-path $manifest --target-dir $target --target $triple
if ($LASTEXITCODE -ne 0) { throw 'Windows release build failed.' }

$output = New-Item -ItemType Directory -Path $OutputDirectory -Force
Copy-Item -LiteralPath (Join-Path $target "$triple/release/visualizer-engine.exe") -Destination $output.FullName
if ($FfmpegDirectory) {
    foreach ($name in 'ffmpeg.exe', 'ffprobe.exe') {
        Copy-Item -LiteralPath (Join-Path $FfmpegDirectory $name) -Destination $output.FullName
    }
}
@'
@echo off
"%~dp0visualizer-engine.exe" play %*
if errorlevel 1 pause
'@ | Set-Content -LiteralPath (Join-Path $output.FullName 'Baslat.bat') -Encoding ascii
Write-Output $output.FullName
