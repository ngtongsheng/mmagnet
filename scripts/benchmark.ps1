# Compares the download speed, memory and CPU time of rsmagnet and qBittorrent on this PC, over loopback only.
# qBittorrent is not installed: winget fetches its installer and checks the hash, 7-Zip unpacks it into the temp
# folder, and it runs from there with its own profile. Everything this script starts or writes is removed at the
# end, also after a failure, Ctrl+C or a killed script; only the CSV stays. The programs of rsmagnet's side are
# the ignored tests in tests/speed.rs. A full run writes about 38 GB.
#
#   powershell -NoProfile -ExecutionPolicy Bypass -File scripts/benchmark.ps1 -SevenZip <path to 7z.exe>
param(
    # Needed only while qBittorrent is not unpacked yet. Default: 7z on the PATH.
    [string]$SevenZip,
    # Separated by commas.
    [string]$Scenarios = 'fast,distant,web,difficult',
    [int]$Rounds = 5,
    # For a trial run: this size instead of each scenario's own.
    [int]$MiB = 0,
    # Leaves the unpacked qBittorrent in the temp folder for the next run.
    [switch]$Keep,
    [string]$Results = (Join-Path $env:TEMP "rsmagnet-benchmark-$(Get-Date -Format yyyyMMdd-HHmmss).csv")
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version 2
Add-Type -AssemblyName System.Net.Http, Microsoft.VisualBasic

$repository = Split-Path $PSScriptRoot
$root = Join-Path $env:TEMP 'rsmagnet-benchmark'
$work = Join-Path $root 'work'
$installer = Join-Path $root 'installer'
$unpacked = Join-Path $root 'qbittorrent'
$qbittorrent = Join-Path $unpacked 'qbittorrent.exe'
$pidFile = Join-Path $root 'pids.txt'
$started = New-Object Collections.ArrayList

# Upload limit in KiB/s for each seeder and delay in each direction; 0 is none. `web` has no seeder. The peers of
# `difficult` choke, stay silent, reset and are slow: tests/speed/seeders.rs has their limits and times.
$known = @{
    fast      = @{ MiB = 2048; Part = 'seeders'; Seeders = 4; UploadKiB = 0; DelayMs = 0 }
    distant   = @{ MiB = 512; Part = 'seeders'; Seeders = 10; UploadKiB = 2048; DelayMs = 40 }
    web       = @{ MiB = 1024; Part = 'seeders'; Seeders = 0; UploadKiB = 0; DelayMs = 0 }
    difficult = @{ MiB = 256; Part = 'difficult_seeders'; Seeders = 8; UploadKiB = 0; DelayMs = 0 }
}

function Get-FreeBytes { (New-Object Microsoft.VisualBasic.Devices.ComputerInfo).AvailablePhysicalMemory }

function Get-Build { Get-Process cargo, rustc, link -ErrorAction SilentlyContinue }

# Waits until the PC is quiet enough for a run.
function Wait-Quiet {
    $deadline = (Get-Date).AddMinutes(10)
    while ($true) {
        $loads = foreach ($i in 1..3) {
            Start-Sleep -Seconds 1
            (Get-CimInstance Win32_PerfFormattedData_PerfOS_Processor -Filter "Name='_Total'").PercentProcessorTime
        }
        $load = [int]($loads | Measure-Object -Average).Average
        $free = Get-FreeBytes
        if ($free -ge 4GB -and $load -lt 20 -and -not (Get-Build)) {
            return @{ FreeMiB = [int]($free / 1MB); Load = $load }
        }
        $state = "$([int]($free / 1MB)) MiB free, $load % CPU load, build running: $([bool](Get-Build))"
        if ((Get-Date) -gt $deadline) { throw "the PC did not get quiet in 10 minutes: $state" }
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

# The next JSON line that a part prints. `$whileWaiting` runs again and again until it is there.
function Read-Report($process, [scriptblock]$whileWaiting = {}) {
    $deadline = (Get-Date).AddMinutes(10)
    $said = @()
    while ($true) {
        $line = $process.StandardOutput.ReadLineAsync()
        while (-not $line.IsCompleted) {
            & $whileWaiting
            if ((Get-Date) -gt $deadline) { throw 'a part of the benchmark did not answer in 10 minutes' }
            Start-Sleep -Milliseconds 25
        }
        if ($null -eq $line.Result) { throw "a part of the benchmark failed:`n$($said -join "`n")" }
        if ($line.Result.StartsWith('{')) { return $line.Result | ConvertFrom-Json }
        $said += $line.Result
    }
}

# Takes a sample of the measured program and of where its data comes from, every 250 ms at most.
function Add-Sample($run, [switch]$Now) {
    $at = $run.Clock.Elapsed.TotalMilliseconds
    if (-not $Now -and $at -lt $run.Next) { return }
    $run.Next = $at + 250
    $run.Program.Refresh()
    $run.Source.Refresh()
    if ($run.Program.HasExited) { throw 'the measured program has ended' }
    [void]$run.Samples.Add([pscustomobject]@{
            At         = $at
            Private    = $run.Program.PrivateMemorySize64
            WorkingSet = $run.Program.WorkingSet64
            Cpu        = $run.Program.TotalProcessorTime.TotalMilliseconds
            SourceCpu  = $run.Source.TotalProcessorTime.TotalMilliseconds
        })
    if ((Get-FreeBytes) -lt 2GB) { throw 'disturbed: less than 2 GiB free' }
    if (Get-Build) { throw 'disturbed: a build started' }
}

function New-Run($program, $source) {
    @{ Program = $program; Source = $source; Clock = [Diagnostics.Stopwatch]::StartNew(); Next = 0; Samples = New-Object Collections.ArrayList }
}

# The CPU time at a moment between two samples.
function Get-CpuAt($samples, $at, $name) {
    $before = $samples[0]
    foreach ($sample in $samples) {
        if ($sample.At -ge $at) {
            if ($sample.At -eq $before.At) { return $sample.$name }
            return $before.$name + ($sample.$name - $before.$name) * ($at - $before.At) / ($sample.At - $before.At)
        }
        $before = $sample
    }
    $before.$name
}

# The figures of a run whose download ended at `$at` of its clock.
function Get-Figures($run, $at) {
    $samples = $run.Samples
    $during = @($samples | Where-Object { $_.At -le $at })
    @{
        peak_private_mib = [math]::Round(($during | Measure-Object Private -Maximum).Maximum / 1MB, 1)
        peak_ws_mib      = [math]::Round(($during | Measure-Object WorkingSet -Maximum).Maximum / 1MB, 1)
        cpu_s            = [math]::Round(((Get-CpuAt $samples $at 'Cpu') - $samples[0].Cpu) / 1000, 2)
        source_cpu_s     = [math]::Round(((Get-CpuAt $samples $at 'SourceCpu') - $samples[0].SourceCpu) / 1000, 2)
    }
}

function Measure-Rsmagnet($folder, $torrent, $peers, $source) {
    $install = Join-Path $folder 'home'
    $worker = Start-Part 'worker' @{ RSMAGNET_HOME = $install; RSMAGNET_SPEED_PEERS = $peers }
    [void](Read-Report $worker)
    Start-Sleep -Seconds 2
    $run = New-Run $worker $source
    Add-Sample $run -Now
    $download = Start-Part 'download' @{ RSMAGNET_HOME = $install; RSMAGNET_SPEED_TORRENT = $torrent }
    $report = Read-Report $download { Add-Sample $run }
    $ended = $run.Clock.Elapsed.TotalMilliseconds
    Add-Sample $run -Now
    $figures = Get-Figures $run ($ended - $report.ended_ms + $report.downloaded_ms)
    $figures.download_ms = $report.downloaded_ms
    $figures.checks_ms = $report.ended_ms - $report.downloaded_ms
    # With the safety checks.
    $figures.peak_private_checks_mib = [math]::Round(($run.Samples | Measure-Object Private -Maximum).Maximum / 1MB, 1)
    $figures
}

function Get-FreePort {
    $listener = New-Object Net.Sockets.TcpListener ([Net.IPAddress]::Loopback), 0
    $listener.Start()
    $listener.LocalEndpoint.Port
    $listener.Stop()
}

# A new profile: loopback only, nothing that looks for peers, no window, no questions, no downloads of its own.
function New-Profile($folder, $webPort) {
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
Session\InterfaceAddress=127.0.0.1
Session\Port=$(Get-FreePort)
Session\DHTEnabled=false
Session\LSDEnabled=false
Session\PeXEnabled=false
Session\BTProtocol=TCP
Session\Encryption=2
Session\RefreshInterval=100
Session\DefaultSavePath=$($downloads.Replace('\', '/'))
"@ | Set-Content -Encoding Ascii (Join-Path $config 'qBittorrent.ini')
    Join-Path $folder 'profile'
}

function Send-Form($http, $address, $content) {
    $response = $http.PostAsync($address, $content).GetAwaiter().GetResult()
    [void]$response.EnsureSuccessStatusCode()
}

function Measure-QBittorrent($folder, $torrent, $peers, $source) {
    $port = Get-FreePort
    $api = "http://127.0.0.1:$port/api/v2"
    $profileFolder = New-Profile $folder $port
    $process = Start-Program $qbittorrent "`"--profile=$profileFolder`"" @{}
    $http = New-Object Net.Http.HttpClient
    try {
        $deadline = (Get-Date).AddSeconds(60)
        while ($true) {
            try { [void]$http.GetStringAsync("$api/app/version").GetAwaiter().GetResult(); break }
            catch { if ((Get-Date) -gt $deadline) { throw "qBittorrent does not answer: $_" } }
            Start-Sleep -Milliseconds 100
        }
        Start-Sleep -Seconds 2
        $run = New-Run $process $source
        Add-Sample $run -Now
        $from = $run.Clock.Elapsed.TotalMilliseconds

        $content = New-Object Net.Http.MultipartFormDataContent
        $file = New-Object Net.Http.ByteArrayContent (, [IO.File]::ReadAllBytes($torrent))
        $content.Add($file, 'torrents', 'speed.torrent')
        Send-Form $http "$api/torrents/add" $content

        $addPeers = $peers -ne 'none'
        while ($true) {
            $job = ($http.GetStringAsync("$api/torrents/info").GetAwaiter().GetResult() | ConvertFrom-Json) | Select-Object -First 1
            if ($job -and $addPeers) {
                $form = New-Object 'Collections.Generic.Dictionary[string,string]'
                $form.Add('hashes', $job.hash)
                $form.Add('peers', $peers.Replace(',', '|'))
                Send-Form $http "$api/torrents/addPeers" (New-Object Net.Http.FormUrlEncodedContent $form)
                $addPeers = $false
            }
            # An upload state: every piece has arrived and passed its hash check.
            if ($job -and $job.progress -ge 1 -and $job.state -match 'UP$|^uploading$') { break }
            if ($job -and $job.state -match 'error|missingFiles') { throw "qBittorrent: $($job.state)" }
            if ($run.Clock.Elapsed.TotalMinutes -gt 10) { throw "qBittorrent is too slow: $($job | ConvertTo-Json)" }
            Add-Sample $run
            Start-Sleep -Milliseconds 50
        }
        $done = $run.Clock.Elapsed.TotalMilliseconds
        Add-Sample $run -Now
    } finally {
        $http.Dispose()
    }
    $figures = Get-Figures $run $run.Samples[$run.Samples.Count - 1].At
    $figures.download_ms = [int]($done - $from)
    $figures.checks_ms = $null
    $figures.peak_private_checks_mib = $null
    $figures
}

function Invoke-Scenario($name) {
    $scenario = $known[$name]
    $size = if ($MiB) { $MiB } else { $scenario.MiB }
    $data = Join-Path $work "data-$name"
    $variables = @{ RSMAGNET_SPEED_DATA = $data; RSMAGNET_SPEED_MIB = $size }
    $server = $null
    if (-not $scenario.Seeders) {
        $server = Start-Part 'web_server' @{ RSMAGNET_SPEED_DATA = $data; RSMAGNET_SPEED_ANSWERS = 'exact' }
        $variables.RSMAGNET_SPEED_WEB_SEED = (Read-Report $server).url
    }
    Write-Host "${name}: making $size MiB"
    $make = Start-Part 'make' $variables
    $torrent = (Read-Report $make).torrent
    $make.WaitForExit()
    if ($server) {
        $source = $server
        $peers = 'none'
    } else {
        $variables = @{ RSMAGNET_SPEED_DATA = $data; RSMAGNET_SPEED_SEEDERS = $scenario.Seeders }
        if ($scenario.UploadKiB) { $variables.RSMAGNET_SPEED_UPLOAD_KIB = $scenario.UploadKiB }
        if ($scenario.DelayMs) { $variables.RSMAGNET_SPEED_DELAY_MS = $scenario.DelayMs }
        $source = Start-Part $scenario.Part $variables
        $peers = (Read-Report $source).peers -join ','
    }
    # Read once, so that both programs get the data from the file cache from the first run on.
    # The seeders hold the file open for writing.
    $stream = [IO.File]::Open((Join-Path $data 'speed.mkv'), 'Open', 'Read', 'ReadWrite')
    $stream.CopyTo([IO.Stream]::Null)
    $stream.Dispose()

    foreach ($round in 1..$Rounds) {
        $order = @('rsmagnet', 'qbittorrent')
        if ($round % 2 -eq 0) { [array]::Reverse($order) }
        foreach ($program in $order) {
            Invoke-Run $name $round $program $size $torrent $peers $source
        }
    }

    $source.StandardInput.Close()
    if ($server) {
        $report = Read-Report $server
        Write-Host "${name}: the web server got $($report.requests) requests for $([int]($report.bytes / 1MB)) MiB"
    }
    Stop-Started $source
    Remove-Folder $data
}

# One run of one program, repeated if the PC was disturbed during it.
function Invoke-Run($name, $round, $program, $size, $torrent, $peers, $source) {
    foreach ($attempt in 1..3) {
        $quiet = Wait-Quiet
        $folder = Join-Path $work "$name-$round-$program-$attempt"
        New-Item -ItemType Directory $folder | Out-Null
        $before = $started.Count
        $figures = @{}
        $disturbed = ''
        try {
            $figures = if ($program -eq 'rsmagnet') { Measure-Rsmagnet $folder $torrent $peers $source }
            else { Measure-QBittorrent $folder $torrent $peers $source }
        } catch {
            if ("$_" -notlike 'disturbed:*') { throw }
            $disturbed = "$_"
        } finally {
            for ($i = $before; $i -lt $started.Count; $i++) { Stop-Started $started[$i] }
            Remove-Folder $folder
        }
        $row = [ordered]@{ scenario = $name; round = $round; program = $program; mib = $size; thrown_away = $disturbed }
        foreach ($column in 'download_ms', 'checks_ms', 'peak_private_mib', 'peak_private_checks_mib', 'peak_ws_mib', 'cpu_s', 'source_cpu_s') {
            $row[$column] = $figures[$column]
        }
        $row.free_before_mib = $quiet.FreeMiB
        $row.load_before_percent = $quiet.Load
        [pscustomobject]$row | Export-Csv -LiteralPath $Results -Append -NoTypeInformation
        if (-not $disturbed) {
            Write-Host ("{0} {1} {2}: {3:n2} s, {4} MiB private, {5} s CPU" -f $name, $round, $program, ($figures.download_ms / 1000), $figures.peak_private_mib, $figures.cpu_s)
            return
        }
        Write-Host "$name $round ${program}: thrown away, $disturbed"
    }
    throw "three runs in a row were disturbed"
}

# Median, lowest and highest.
function Get-Spread($values) {
    $sorted = @($values | ForEach-Object { [double]$_ } | Sort-Object)
    $middle = [math]::Floor($sorted.Count / 2)
    $median = $sorted[$middle]
    if ($sorted.Count % 2 -eq 0) { $median = ($sorted[$middle - 1] + $median) / 2 }
    @{ Median = $median; Lowest = $sorted[0]; Highest = $sorted[-1] }
}

function Write-Table {
    $rows = @(Import-Csv -LiteralPath $Results | Where-Object { -not $_.thrown_away })
    Write-Host ''
    Write-Host '| Scenario | Program | Time s: median (lowest-highest) | Peak private MiB | Peak working set MiB | CPU s | Source CPU s |'
    Write-Host '|---|---|---|---|---|---|---|'
    $columns = @{ download_ms = 1000; peak_private_mib = 1; peak_ws_mib = 1; cpu_s = 1; source_cpu_s = 1 }
    $verdicts = @()
    foreach ($name in $rows.scenario | Select-Object -Unique) {
        $medians = @{}
        foreach ($program in 'rsmagnet', 'qbittorrent') {
            $runs = @($rows | Where-Object { $_.scenario -eq $name -and $_.program -eq $program })
            $cells = @{}
            foreach ($column in $columns.Keys) {
                $spread = Get-Spread ($runs | ForEach-Object $column)
                $divisor = $columns[$column]
                $cells[$column] = '{0:0.##} ({1:0.##}-{2:0.##})' -f ($spread.Median / $divisor), ($spread.Lowest / $divisor), ($spread.Highest / $divisor)
                $medians["$program $column"] = $spread.Median
                if ($column -eq 'download_ms') {
                    $off = [math]::Max($spread.Median - $spread.Lowest, $spread.Highest - $spread.Median) / $spread.Median
                    if ($off -gt 0.15) { $verdicts += "$name ${program}: a run is $([int]($off * 100)) % from the median" }
                }
            }
            Write-Host "| $name | $program | $($cells.download_ms) | $($cells.peak_private_mib) | $($cells.peak_ws_mib) | $($cells.cpu_s) | $($cells.source_cpu_s) |"
        }
        $time = ($medians['rsmagnet download_ms'] / $medians['qbittorrent download_ms'] - 1) * 100
        $memory = $medians['rsmagnet peak_private_mib'] - $medians['qbittorrent peak_private_mib']
        $met = if ($time -le 10 -and $memory -le 0) { 'met' } else { 'not met' }
        $verdicts += "$name P18 ${met}: time {0:+0;-0;0} %, private memory {1:+0;-0;0} MiB" -f $time, $memory
    }
    Write-Host ''
    $verdicts | ForEach-Object { Write-Host $_ }
}

$names = @($Scenarios.Split(',') | ForEach-Object Trim)
foreach ($name in $names) { if (-not $known.ContainsKey($name)) { throw "no such scenario: $name" } }

# Before the first file is written, so that nothing of another run is deleted.
$installed = Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\*',
    'HKLM:\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\*',
    'HKCU:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\*' -ErrorAction SilentlyContinue |
    Where-Object { $_.PSObject.Properties['DisplayName'] -and $_.DisplayName -like 'qBittorrent*' }
if ($installed) { throw 'a qBittorrent is installed on this PC: the benchmark does not run next to it' }
if (Get-Process qbittorrent -ErrorAction SilentlyContinue) { throw 'a qBittorrent is running: end it first' }
if (Get-Process speed-* -ErrorAction SilentlyContinue) { throw 'a benchmark is running already' }

$watchdog = $null
$environment = $env:RSMAGNET_HOME
try {
    Remove-Folder $work
    Remove-Folder $installer
    New-Item -ItemType Directory -Force $work | Out-Null
    Set-Content $pidFile $null
    $watchdog = Start-Watchdog
    Get-QBittorrent
    $speed = Build-Programs
    Write-Host "results: $Results"
    foreach ($name in $names) { Invoke-Scenario $name }
    Write-Table
} finally {
    foreach ($process in $started) { Stop-Started $process }
    Remove-Folder $work
    Remove-Folder $installer
    if (-not $Keep) { Remove-Folder $unpacked }
    Remove-Item -LiteralPath $pidFile -ErrorAction SilentlyContinue
    if ((Test-Path -LiteralPath $root) -and -not (Get-ChildItem -LiteralPath $root)) { Remove-Item -LiteralPath $root }
    if ($watchdog) { Stop-Started $watchdog }
}
