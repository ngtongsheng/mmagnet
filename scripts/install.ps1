# Builds the command (mmagnet) and the desktop app (Magnet) and installs both for this user, with a Start menu entry.
# A program that is running is renamed aside and goes on in its old version; nothing is stopped.
#
#   powershell -NoProfile -ExecutionPolicy Bypass -File scripts/install.ps1
param(
    [string]$CargoBin = (Join-Path $(if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $env:USERPROFILE '.cargo' }) 'bin'),
    [string]$AppDir = (Join-Path $env:LOCALAPPDATA 'Programs\Magnet'),
    [string]$ShortcutDir = [Environment]::GetFolderPath('Programs'),
    # Installs what is already built.
    [switch]$SkipBuild
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version 2

function Resolve-Folder($path) { $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($path) }

function Get-Hash($file) { (Get-FileHash -LiteralPath $file).Hash }

# Windows does not let a running program be opened for writing. The path of its process is no help: it still names
# the place the program was started from, not the one it was renamed to.
function Test-InUse($file) {
    try {
        [IO.File]::Open($file, 'Open', 'ReadWrite', 'ReadWrite, Delete').Close()
        $false
    } catch [IO.IOException] {
        $true
    }
}

# Puts `$built` at `$installed`. The file that was there becomes the next free `-old-<n>.exe`.
function Install-Program($built, $installed) {
    if ((Test-Path -LiteralPath $installed) -and (Get-Hash $built) -eq (Get-Hash $installed)) {
        Write-Host "up to date: $installed"
        return
    }
    New-Item -ItemType Directory -Force (Split-Path $installed) | Out-Null
    $stem = $installed -replace '\.exe$'
    $new = "$stem-new.exe"
    $old = $null
    try {
        Copy-Item -LiteralPath $built $new -Force
        if (Test-Path -LiteralPath $installed) {
            $n = 1
            while (Test-Path -LiteralPath "$stem-old-$n.exe") { $n++ }
            Move-Item -LiteralPath $installed "$stem-old-$n.exe"
            $old = "$stem-old-$n.exe"
        }
        Move-Item -LiteralPath $new $installed
    } catch {
        if ($old) { Move-Item -LiteralPath $old $installed }
        Remove-Item -LiteralPath $new -ErrorAction SilentlyContinue
        throw
    }
    Write-Host "installed: $installed"
}

$repository = Split-Path $PSScriptRoot
$CargoBin = Resolve-Folder $CargoBin
$AppDir = Resolve-Folder $AppDir
$ShortcutDir = Resolve-Folder $ShortcutDir

Push-Location $repository
try {
    if (-not $SkipBuild) {
        pnpm --dir app install --frozen-lockfile
        if ($LASTEXITCODE) { throw 'pnpm could not install the packages of the app' }
        pnpm --dir app tauri build
        if ($LASTEXITCODE) { throw 'the app did not build' }
        cargo build --release --locked
        if ($LASTEXITCODE) { throw 'the command did not build' }
    }
    $metadata = cargo metadata --format-version 1 --no-deps --locked
    if ($LASTEXITCODE) { throw 'cargo could not say where the build is' }
} finally {
    Pop-Location
}
$release = Join-Path ($metadata | ConvertFrom-Json).target_directory 'release'

$command = @{ Built = Join-Path $release 'mmagnet.exe'; Installed = Join-Path $CargoBin 'mmagnet.exe' }
$app = @{ Built = Join-Path $release 'mmagnet-app.exe'; Installed = Join-Path $AppDir 'Magnet.exe' }
foreach ($program in $command, $app) {
    if (-not (Test-Path -LiteralPath $program.Built)) { throw "not built: $($program.Built)" }
}
foreach ($program in $command, $app) { Install-Program $program.Built $program.Installed }
# The picture of Magnet's notifications: Windows takes a file for it, not the icon of the program.
Copy-Item -LiteralPath (Join-Path $repository 'app/src-tauri/icons/icon.png') (Join-Path $AppDir 'Magnet.png') -Force

New-Item -ItemType Directory -Force $ShortcutDir | Out-Null
$shortcut = (New-Object -ComObject WScript.Shell).CreateShortcut((Join-Path $ShortcutDir 'Magnet.lnk'))
$shortcut.TargetPath = $app.Installed
$shortcut.WorkingDirectory = $AppDir
$shortcut.Save()

foreach ($program in $command, $app) {
    if ((Get-Hash $program.Built) -ne (Get-Hash $program.Installed)) { throw "not what was built: $($program.Installed)" }
    $stem = [IO.Path]::GetFileNameWithoutExtension($program.Installed)
    $copies = Get-ChildItem -LiteralPath (Split-Path $program.Installed) -File |
        Where-Object { $_.Name -match "^$stem-old-\d+\.exe$" }
    foreach ($copy in $copies) {
        if (Test-InUse $copy.FullName) {
            Write-Host "still running in its old version: $stem (now $($copy.Name))"
        } elseif ($program.Installed -eq $app.Installed) {
            # Only in Magnet's own folder: cargo's holds other people's programs too.
            Remove-Item -LiteralPath $copy.FullName
        }
    }
}
