# What scripts/benchmark.ps1 and scripts/benchmark-swarm.ps1 share. Dot-sourced: a script first sets
# $SevenZip (may be empty) and $Keep, and calls Assert-NoQBittorrent before it writes anything.

$repository = Split-Path $PSScriptRoot
$root = Join-Path $env:TEMP 'rsmagnet-benchmark'
$work = Join-Path $root 'work'
$installer = Join-Path $root 'installer'
$unpacked = Join-Path $root 'qbittorrent'
$qbittorrent = Join-Path $unpacked 'qbittorrent.exe'
$pidFile = Join-Path $root 'pids.txt'
$started = New-Object Collections.ArrayList

function Get-FreeBytes { (New-Object Microsoft.VisualBasic.Devices.ComputerInfo).AvailablePhysicalMemory }

function Get-Build { Get-Process cargo, rustc, link -ErrorAction SilentlyContinue }

# Waits until the PC is quiet enough for a run.
function Wait-Quiet([int]$maxLoad = 20, [int]$minutes = 10) {
    $deadline = (Get-Date).AddMinutes($minutes)
    while ($true) {
        $loads = foreach ($i in 1..3) {
            Start-Sleep -Seconds 1
            (Get-CimInstance Win32_PerfFormattedData_PerfOS_Processor -Filter "Name='_Total'").PercentProcessorTime
        }
        $load = [int]($loads | Measure-Object -Average).Average
        $free = Get-FreeBytes
        if ($free -ge 4GB -and $load -lt $maxLoad -and -not (Get-Build)) {
            return @{ FreeMiB = [int]($free / 1MB); Load = $load }
        }
        $state = "$([int]($free / 1MB)) MiB free, $load % CPU load, build running: $([bool](Get-Build))"
        if ((Get-Date) -gt $deadline) { throw "the PC did not get quiet in $minutes minutes: $state" }
        Write-Host "waiting: $state"
        Start-Sleep -Seconds 5
    }
}

# Notes a process, so that it ends with this script.
function Add-Started($process) {
    [void]$started.Add($process)
    Add-Content $pidFile "$($process.Id) $($process.StartTime.Ticks)"
    $process
}

function Stop-Started($process) {
    if ($process.HasExited) { return }
    # Windows PowerShell turns what a program writes to stderr into an error.
    $ErrorActionPreference = 'Continue'
    taskkill.exe /F /T /PID $process.Id 2>&1 | Out-Null
    [void]$process.WaitForExit(10000)
}

function Remove-Folder($folder) {
    foreach ($attempt in 1..10) {
        if (-not (Test-Path -LiteralPath $folder)) { return }
        # A virus scanner can hold a new file open for a moment.
        try { Remove-Item -LiteralPath $folder -Recurse -Force; return } catch { Start-Sleep -Seconds 1 }
    }
    Write-Warning "could not delete $folder"
}

# Ends the processes and deletes the files if this script is killed and cannot do it itself.
function Start-Watchdog {
    $quoted = @($pidFile, $work, $installer, $unpacked, $root) | ForEach-Object { "'" + $_.Replace("'", "''") + "'" }
    $pids, $workFolder, $installerFolder, $unpackedFolder, $rootFolder = $quoted
    $folders = "$workFolder, $installerFolder"
    if (-not $Keep) { $folders = "$folders, $unpackedFolder" }
    $code = @"
Wait-Process -Id $PID -ErrorAction SilentlyContinue
foreach (`$line in Get-Content $pids -ErrorAction SilentlyContinue) {
    `$id, `$ticks = `$line.Split(' ')
    `$process = Get-Process -Id `$id -ErrorAction SilentlyContinue
    if (`$process -and "`$(`$process.StartTime.Ticks)" -eq `$ticks) { taskkill.exe /F /T /PID `$id }
}
foreach (`$attempt in 1..10) {
    Start-Sleep -Seconds 1
    Remove-Item -LiteralPath $folders, $pids -Recurse -Force -ErrorAction SilentlyContinue
}
if (-not (Get-ChildItem -LiteralPath $rootFolder -ErrorAction SilentlyContinue)) { Remove-Item -LiteralPath $rootFolder }
"@
    $encoded = [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($code))
    Start-Process powershell.exe -WindowStyle Hidden -PassThru -ArgumentList '-NoProfile', '-EncodedCommand', $encoded
}

function Get-QBittorrent {
    if (Test-Path -LiteralPath $qbittorrent) { return }
    if (-not $SevenZip) { $SevenZip = (Get-Command 7z.exe -ErrorAction SilentlyContinue | ForEach-Object Source) }
    if (-not $SevenZip -or -not (Test-Path -LiteralPath $SevenZip)) { throw 'no 7-Zip: pass -SevenZip <path to 7z.exe>' }
    winget download --id qBittorrent.qBittorrent --exact --download-directory $installer --accept-package-agreements --accept-source-agreements --disable-interactivity | Out-Host
    if ($LASTEXITCODE) { throw 'winget could not download qBittorrent' }
    $setup = Get-ChildItem -LiteralPath $installer -Filter *.exe | Select-Object -First 1
    & $SevenZip x -y "-o$unpacked" $setup.FullName | Out-Null
    if ($LASTEXITCODE -or -not (Test-Path -LiteralPath $qbittorrent)) { throw '7-Zip could not unpack qBittorrent' }
    Remove-Folder $installer
}

# Builds the test program and returns its path.
function Build-Programs {
    $jobs = $env:CARGO_BUILD_JOBS
    if ((Get-FreeBytes) -lt 8GB) { $env:CARGO_BUILD_JOBS = '4' }
    Push-Location $repository
    try {
        $messages = cargo test --release --locked --test speed --no-run --message-format=json-render-diagnostics
        if ($LASTEXITCODE) { throw 'the build failed' }
    } finally {
        Pop-Location
        $env:CARGO_BUILD_JOBS = $jobs
    }
    $messages | ForEach-Object { $_ | ConvertFrom-Json } |
        Where-Object { $_.reason -eq 'compiler-artifact' -and $_.target.name -eq 'speed' } |
        ForEach-Object executable
}

function Start-Program($file, $arguments, [hashtable]$variables) {
    $info = New-Object Diagnostics.ProcessStartInfo $file, $arguments
    $info.UseShellExecute = $false
    $info.WorkingDirectory = $work
    $info.RedirectStandardInput = $true
    $info.RedirectStandardOutput = $true
    foreach ($name in $variables.Keys) { $info.EnvironmentVariables[$name] = [string]$variables[$name] }
    Add-Started ([Diagnostics.Process]::Start($info))
}

# One part of tests/speed.rs, told what to do by variables named RSMAGNET_SPEED_*.
function Start-Part($part, [hashtable]$variables) {
    Start-Program $speed "--exact $part --ignored --nocapture" $variables
}

# Free for TCP and for UDP: Windows reserves port ranges for each, and qBittorrent needs both, its DHT too.
# The ports that Windows hands out itself can run through such a range, so this picks its own.
function Get-FreePort {
    foreach ($attempt in 1..100) {
        $port = Get-Random -Minimum 20000 -Maximum 45000
        $udp = New-Object Net.Sockets.Socket ([Net.Sockets.AddressFamily]::InterNetwork), ([Net.Sockets.SocketType]::Dgram), ([Net.Sockets.ProtocolType]::Udp)
        $tcp = New-Object Net.Sockets.TcpListener ([Net.IPAddress]::Loopback), $port
        try {
            $udp.Bind((New-Object Net.IPEndPoint ([Net.IPAddress]::Loopback), $port))
            $tcp.Start()
            return $port
        } catch [Net.Sockets.SocketException] {
            Write-Verbose "port $port is taken"
        } finally {
            $tcp.Stop()
            $udp.Close()
        }
    }
    throw 'no port is free for TCP and UDP'
}

function Send-Form($http, $address, $content) {
    $response = $http.PostAsync($address, $content).GetAwaiter().GetResult()
    [void]$response.EnsureSuccessStatusCode()
}

# Before the first file is written, so that nothing of another run is deleted.
function Assert-NoQBittorrent {
    $installed = Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\*',
        'HKLM:\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\*',
        'HKCU:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\*' -ErrorAction SilentlyContinue |
        Where-Object { $_.PSObject.Properties['DisplayName'] -and $_.DisplayName -like 'qBittorrent*' }
    if ($installed) { throw 'a qBittorrent is installed on this PC: the benchmark does not run next to it' }
    if (Get-Process qbittorrent -ErrorAction SilentlyContinue) { throw 'a qBittorrent is running: end it first' }
    if (Get-Process speed-* -ErrorAction SilentlyContinue) { throw 'a benchmark is running already' }
}

# Empties the work folder and notes processes from here on. Returns the watchdog.
function Initialize-Work {
    Remove-Folder $work
    Remove-Folder $installer
    New-Item -ItemType Directory -Force $work | Out-Null
    Set-Content $pidFile $null
    Start-Watchdog
}

# Ends the processes and deletes the files of Initialize-Work and everything after it.
function Clear-Work($watchdog) {
    foreach ($process in $started) { Stop-Started $process }
    Remove-Folder $work
    Remove-Folder $installer
    if (-not $Keep) { Remove-Folder $unpacked }
    Remove-Item -LiteralPath $pidFile -ErrorAction SilentlyContinue
    if ((Test-Path -LiteralPath $root) -and -not (Get-ChildItem -LiteralPath $root)) { Remove-Item -LiteralPath $root }
    if ($watchdog) { Stop-Started $watchdog }
}

# A new qBittorrent profile: no window, no questions, no downloads of its own, a web interface on
# loopback. The lines of `$session` make up its BitTorrent section.
function New-Profile($folder, $webPort, [string[]]$session) {
    $config = Join-Path $folder 'profile\qBittorrent\config'
    $downloads = Join-Path $folder 'downloads'
    New-Item -ItemType Directory $config, $downloads | Out-Null
    # The web interface does not start without a password. This one is random and never used.
    $salt = [Convert]::ToBase64String([guid]::NewGuid().ToByteArray())
    $hash = [Convert]::ToBase64String([byte[]](1..4 | ForEach-Object { [guid]::NewGuid().ToByteArray() }))
    @"
[LegalNotice]
Accepted=true

[GUI]
StartUpWindowState=Hidden
Notifications\Enabled=false

[Network]
PortForwardingEnabled=false

[Preferences]
Advanced\updateCheck=false
Connection\ResolvePeerCountries=false
WebUI\Enabled=true
WebUI\Address=127.0.0.1
WebUI\Port=$webPort
WebUI\LocalHostAuth=false
WebUI\UseUPnP=false
WebUI\Password_PBKDF2="@ByteArray(${salt}:$hash)"

[BitTorrent]
$($session -join "`r`n")
Session\Port=$(Get-FreePort)
Session\RefreshInterval=100
Session\DefaultSavePath=$($downloads.Replace('\', '/'))
"@ | Set-Content -Encoding Ascii (Join-Path $config 'qBittorrent.ini')
    Join-Path $folder 'profile'
}

# Starts qBittorrent with a profile and waits until its web interface answers at `$api`.
function Start-QBittorrent($profileFolder, $http, $api) {
    $process = Start-Program $qbittorrent "`"--profile=$profileFolder`"" @{}
    $deadline = (Get-Date).AddSeconds(60)
    while ($true) {
        try { [void]$http.GetStringAsync("$api/app/version").GetAwaiter().GetResult(); break }
        catch { if ((Get-Date) -gt $deadline) { throw "qBittorrent does not answer: $_" } }
        Start-Sleep -Milliseconds 100
    }
    Start-Sleep -Seconds 2
    $process
}

function Add-QBittorrentFile($http, $api, $torrent) {
    $content = New-Object Net.Http.MultipartFormDataContent
    $file = New-Object Net.Http.ByteArrayContent (, [IO.File]::ReadAllBytes($torrent))
    $content.Add($file, 'torrents', 'speed.torrent')
    Send-Form $http "$api/torrents/add" $content
}

# Median, lowest and highest.
function Get-Spread($values) {
    $sorted = @($values | ForEach-Object { [double]$_ } | Sort-Object)
    $middle = [math]::Floor($sorted.Count / 2)
    $median = $sorted[$middle]
    if ($sorted.Count % 2 -eq 0) { $median = ($sorted[$middle - 1] + $median) / 2 }
    @{ Median = $median; Lowest = $sorted[0]; Highest = $sorted[-1] }
}
