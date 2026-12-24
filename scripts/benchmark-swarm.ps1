# Compares how long rsmagnet and qBittorrent take for the same real, legal torrents from their public swarms,
# in pairs that run one after the other. Both get the same .torrent file without its web seeds, the same
# connection, no forwarded port, a 100 KiB/s upload cap and a new profile; qBittorrent has DHT, PeX, uTP and
# encryption on and is otherwise at its defaults. rsmagnet's side is the `swarm` part of tests/speed.rs: its
# worker on the public network, with the engine's lines about peers in a log. qBittorrent is not installed, as
# in scripts/benchmark.ps1. What is downloaded is deleted at once; the results stay in the results folder.
#
#   powershell -NoProfile -ExecutionPolicy Bypass -File scripts/benchmark-swarm.ps1 -SevenZip <path to 7z.exe>
#
# A pair is thrown away, and run once more, only if a program did not start, the PC was not quiet before a
# run (less than 4 GiB free, 50 % CPU load or more, a build, or a download of the user's own rsmagnet), or
# the network was down. A run that does not finish counts as "not finished".
param(
    [string]$SevenZip,
    [int]$Rounds = 5,
    # Rounds start at least this far apart, so that they cover several hours of the day.
    [double]$RoundMinutes = 45,
    # A run stops after this.
    [double]$LimitMinutes = 30,
    # Names of torrents below, separated by commas. Default: all.
    [string]$Only,
    # No run starts unless it fits, counting what was downloaded before this call.
    [long]$BudgetBytes = 18e9,
    [long]$UsedBytes = 0,
    [switch]$Keep,
    [string]$Results = (Join-Path $env:TEMP "rsmagnet-swarm-$(Get-Date -Format yyyyMMdd-HHmmss)")
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version 2
Add-Type -AssemblyName System.Net.Http, Microsoft.VisualBasic

. (Join-Path $PSScriptRoot 'benchmark-common.ps1')

# Published by the projects themselves. The info hash pins the content.
$torrents = @(
    @{ Name = 'debian'; Seeders = 'very many'; Licence = 'Debian: DFSG free software'
        Url = 'https://cdimage.debian.org/debian-cd/current/amd64/bt-cd/debian-13.8.0-amd64-netinst.iso.torrent'
        Hash = 'e75a1a6b922815d64cfa9b8904208d3a85143495'; Bytes = 794820608 }
    @{ Name = 'raspios'; Seeders = 'moderate'; Licence = 'Raspberry Pi OS: free software and redistributable firmware'
        Url = 'https://downloads.raspberrypi.com/raspios_oldstable_lite_arm64/images/raspios_oldstable_lite_arm64-2026-12-20/2026-12-20-raspios-bookworm-arm64-lite.img.xz.torrent'
        Hash = '2bcc6717f765f79abe86ff3d81963068856c5a1d'; Bytes = 445184968 }
    @{ Name = 'raspios-old'; Seeders = 'few'; Licence = 'Raspberry Pi OS: free software and redistributable firmware'
        Url = 'https://downloads.raspberrypi.com/raspios_oldstable_lite_arm64/images/raspios_oldstable_lite_arm64-2026-12-01/2026-12-01-raspios-bookworm-arm64-lite.img.xz.torrent'
        Hash = 'fa4bba3e1be61ead9981b009b05ee3eec38e2a9a'; Bytes = 449040384 }
)

# Protocol overhead and pieces downloaded twice, kept free of the budget for each run.
$overhead = 1.06

# The index after the bencoded value that starts at `$at`.
function Get-BencodeEnd([byte[]]$bytes, [int]$at) {
    if ($bytes[$at] -eq [byte][char]'i') { return [Array]::IndexOf($bytes, [byte][char]'e', $at) + 1 }
    if ($bytes[$at] -eq [byte][char]'l' -or $bytes[$at] -eq [byte][char]'d') {
        $at++
        while ($bytes[$at] -ne [byte][char]'e') { $at = Get-BencodeEnd $bytes $at }
        return $at + 1
    }
    $colon = [Array]::IndexOf($bytes, [byte][char]':', $at)
    $colon + 1 + [int][Text.Encoding]::ASCII.GetString($bytes, $at, $colon - $at)
}

# Fetches a .torrent file and writes it without its web seeds. The `info` dictionary stays byte for byte.
function Get-Torrent($torrent, $folder) {
    $http = New-Object Net.Http.HttpClient
    try { $bytes = $http.GetByteArrayAsync($torrent.Url).GetAwaiter().GetResult() } finally { $http.Dispose() }
    $out = New-Object IO.MemoryStream
    $out.WriteByte([byte][char]'d')
    $hash = ''
    $at = 1
    while ($bytes[$at] -ne [byte][char]'e') {
        $valueAt = Get-BencodeEnd $bytes $at
        $end = Get-BencodeEnd $bytes $valueAt
        $key = [Text.Encoding]::ASCII.GetString($bytes, $at, $valueAt - $at)
        if ($key -eq '4:info') {
            $sha = [Security.Cryptography.SHA1]::Create()
            $hash = -join ($sha.ComputeHash($bytes, $valueAt, $end - $valueAt) | ForEach-Object { $_.ToString('x2') })
        }
        if ($key -ne '8:url-list' -and $key -ne '9:httpseeds') { $out.Write($bytes, $at, $end - $at) }
        $at = $end
    }
    $out.WriteByte([byte][char]'e')
    if ($hash -ne $torrent.Hash) { throw "$($torrent.Name): the info hash is $hash, not $($torrent.Hash)" }
    $torrent.File = Join-Path $folder "$($torrent.Name).torrent"
    [IO.File]::WriteAllBytes($torrent.File, $out.ToArray())
    $bytes.Length
}

function Get-Adapter {
    (Get-NetRoute -DestinationPrefix '0.0.0.0/0' | Sort-Object { $_.RouteMetric + $_.InterfaceMetric } |
        Select-Object -First 1).InterfaceAlias
}

# Everything that came in over the adapter, also what other programs got.
function Get-Received { [long](Get-NetAdapterStatistics -Name $adapter).ReceivedBytes }

function Test-Network {
    $client = New-Object Net.Sockets.TcpClient
    try { $client.ConnectAsync('downloads.raspberrypi.com', 443).Wait(5000) } catch { $false } finally { $client.Dispose() }
}

# Read from its file, so that nothing starts or talks to the user's own worker.
function Test-OwnerIdle {
    $queue = Join-Path $env:LOCALAPPDATA 'rsmagnet\state\jobs.json'
    if (-not (Test-Path -LiteralPath $queue)) { return $true }
    $jobs = Get-Content -Raw -LiteralPath $queue | ConvertFrom-Json
    -not @($jobs | Where-Object { $_ -and $_.state -in 'fetching', 'downloading', 'checking' })
}

# What has been measured of a run. `Samples`: time since the torrent was added, connected peers, verified
# and received bytes.
function New-Measurement($limitBytes) {
    @{ Samples = New-Object Collections.ArrayList; Drops = New-Object Collections.ArrayList; Done = $null
        Incoming = $null; Ended = ''; Limit = $limitBytes; Before = Get-Received; Build = $false }
}

function Add-Point($run, [double]$ms, [int]$peers, [long]$verified, [long]$bytes) {
    [void]$run.Samples.Add([pscustomobject]@{ ms = [int]$ms; peers = $peers; verified = $verified; bytes = $bytes })
}

# Why a run has to stop, or nothing.
function Get-Stop($run, $process, [double]$ms) {
    if (Get-Build) { $run.Build = $true }
    if ($ms -gt $LimitMinutes * 60000) { return 'time limit' }
    if ((Get-Received) - $run.Before -gt $run.Limit) { return 'budget' }
    if ($process.HasExited) { return 'the program ended' }
}

# The whole lines that were added to a log since the last call.
function Read-Lines($log) {
    if (-not (Test-Path -LiteralPath $log.Path)) { return }
    $stream = [IO.File]::Open($log.Path, 'Open', 'Read', 'ReadWrite')
    try {
        [void]$stream.Seek($log.At, 'Begin')
        $text = (New-Object IO.StreamReader $stream).ReadToEnd()
    } finally { $stream.Dispose() }
    $end = $text.LastIndexOf("`n")
    if ($end -lt 0) { return }
    $whole = $text.Substring(0, $end + 1)
    $log.At += [Text.Encoding]::UTF8.GetByteCount($whole)
    $whole.Split("`n") | Where-Object { $_ } | ForEach-Object { $_ | ConvertFrom-Json }
}

function Measure-Rsmagnet($folder, $torrent, $run) {
    $install = Join-Path $folder 'home'
    New-Item -ItemType Directory $install | Out-Null
    # So that the whole image is picked. The upload cap of 100 KiB/s is the default.
    'allowlist = ["iso", "xz"]' | Set-Content -Encoding Ascii (Join-Path $install 'config.toml')
    $log = @{ Path = Join-Path $folder 'swarm.log'; At = 0 }
    $process = Start-Part 'swarm' @{ RSMAGNET_HOME = $install; RSMAGNET_SPEED_TORRENT = $torrent.File
        RSMAGNET_SPEED_LOG = $log.Path }
    $clock = [Diagnostics.Stopwatch]::StartNew()
    $added = $null
    while ($true) {
        foreach ($line in Read-Lines $log) {
            if ($line.message -eq 'added') {
                $added = $line.ms
                Add-Point $run 0 0 0 0
                $clock.Restart()
            } elseif ($line.message -eq 'progress') {
                Add-Point $run ($line.ms - $added) $line.live $line.verified $line.fetched
            } elseif ($line.message -eq 'torrent finished downloading') {
                $run.Done = $line.ms - $added
            } elseif ($line.message -eq 'ended') {
                if ($line.state -notin 'checking', 'done', 'held') { $run.Ended = "job $($line.state): $($line.detail)" }
                elseif ($null -eq $run.Done) { $run.Done = $line.ms - $added }
            } else {
                [void]$run.Drops.Add($line.message)
            }
        }
        if ($null -ne $run.Done -or $run.Ended) { break }
        if ($null -eq $added -and ($process.HasExited -or $clock.Elapsed.TotalSeconds -gt 60)) {
            throw 'rsmagnet did not start'
        }
        if ($null -ne $added) {
            $stop = Get-Stop $run $process $clock.Elapsed.TotalMilliseconds
            if ($stop) { $run.Ended = $stop; break }
        }
        Start-Sleep -Milliseconds 250
    }
}

# What an address answers. Windows PowerShell passes a JSON array on as one object; the variable unrolls it.
function Get-Json($http, $address) {
    $answer = $http.GetStringAsync($address).GetAwaiter().GetResult() | ConvertFrom-Json
    $answer
}

function Measure-QBittorrent($folder, $torrent, $run) {
    $port = Get-FreePort
    $api = "http://127.0.0.1:$port/api/v2"
    # BTProtocol Both is TCP and uTP; Encryption 0 allows and prefers it.
    $profileFolder = New-Profile $folder $port @(
        'Session\GlobalUPSpeedLimit=100'
        'Session\DHTEnabled=true'
        'Session\PeXEnabled=true'
        'Session\BTProtocol=Both'
        'Session\Encryption=0'
    )
    $http = New-Object Net.Http.HttpClient
    try {
        $process = Start-QBittorrent $profileFolder $http $api
        $set = Get-Json $http "$api/app/preferences"
        if ($set.up_limit -ne 102400 -or -not $set.dht -or -not $set.pex -or $set.bittorrent_protocol -ne 0 -or
            $set.encryption -ne 0 -or $set.upnp) { throw 'qBittorrent did not take the settings' }
        # Without its UDP port it would run without DHT and uTP.
        $failed = @(Get-Json $http "$api/log/main?normal=false&info=false&warning=false&critical=true" |
                Where-Object { $_.message -match 'Failed to listen' })
        if ($failed) { throw "qBittorrent: $($failed[0].message)" }
        $clock = [Diagnostics.Stopwatch]::StartNew()
        Add-QBittorrentFile $http $api $torrent.File
        Add-Point $run 0 0 0 0
        $shape = $null
        $look = 0
        $run.Incoming = 0
        while ($true) {
            try {
                $job = Get-Json $http "$api/torrents/info" | Select-Object -First 1
                if ($job) {
                    if (-not $shape) { $shape = Get-Json $http "$api/torrents/properties?hash=$($job.hash)" }
                    # An array of 0, 1 and 2; 2 is a piece that passed its hash check.
                    $states = $http.GetStringAsync("$api/torrents/pieceStates?hash=$($job.hash)").GetAwaiter().GetResult()
                    $have = [regex]::Matches($states, '2').Count
                    $at = $clock.Elapsed.TotalMilliseconds
                    $verified = [math]::Min([long]$have * $shape.piece_size, $torrent.Bytes)
                    if ($have -gt 0 -and $have -eq $shape.pieces_num) { $verified = $torrent.Bytes; $run.Done = [int]$at }
                    Add-Point $run $at ($job.num_seeds + $job.num_leechs) $verified $job.downloaded
                    # A peer that connected to qBittorrent has the flag I. Only a firewall rule lets that happen.
                    if ($at -ge $look) {
                        $look = $at + 2000
                        $peers = (Get-Json $http "$api/sync/torrentPeers?hash=$($job.hash)&rid=0")
                        if ($peers.PSObject.Properties['peers']) {
                            $incoming = @($peers.peers.PSObject.Properties | Where-Object { $_.Value.flags -cmatch 'I' }).Count
                            $run.Incoming = [math]::Max($run.Incoming, $incoming)
                        }
                    }
                    if ($job.state -match 'error|missingFiles') { $run.Ended = "qBittorrent: $($job.state)" }
                }
            } catch {
                if (-not $process.HasExited) { throw }
            }
            if ($null -ne $run.Done -or $run.Ended) { break }
            $stop = Get-Stop $run $process $clock.Elapsed.TotalMilliseconds
            if ($stop) { $run.Ended = $stop; break }
            Start-Sleep -Milliseconds 200
        }
    } finally {
        $http.Dispose()
    }
}

# Seconds until the first sample that `$test` accepts, or nothing.
function Get-When($samples, [scriptblock]$test) {
    foreach ($sample in $samples) { if (& $test $sample) { return [math]::Round($sample.ms / 1000, 1) } }
}

function Get-PeersAt($samples, $second) {
    if ($samples[$samples.Count - 1].ms -lt $second * 1000) { return }
    @($samples | Where-Object { $_.ms -le $second * 1000 })[-1].peers
}

# One run of one program. Returns its row; `thrown` says why the pair does not count.
function Invoke-Run($torrent, $round, $program) {
    $row = [ordered]@{ torrent = $torrent.Name; round = $round; program = $program
        started = (Get-Date -Format 'yyyy-MM-dd HH:mm:ss'); thrown = ''; ended = ''; done_s = $null
        first_peer_s = $null; ten_peers_s = $null; p10_s = $null; p50_s = $null; p90_s = $null
        peers_10s = $null; peers_30s = $null; peers_60s = $null; peers_mean = $null; peers_max = $null; incoming_peers = $null
        verified_bytes = 0; client_bytes = 0; adapter_bytes = 0; build_seen = $false; load_before_percent = $null }
    try {
        $quiet = Wait-Quiet 50 30
        if (-not (Test-OwnerIdle)) { throw 'the PC is not quiet: the own rsmagnet is downloading' }
    } catch {
        $row.thrown = "$_"
        return $row
    }
    if (-not (Test-Network)) { $row.thrown = 'network down'; return $row }
    $row.load_before_percent = $quiet.Load
    $folder = Join-Path $work "$($torrent.Name)-$round-$program-$([guid]::NewGuid().ToString('N').Substring(0, 6))"
    New-Item -ItemType Directory $folder | Out-Null
    $before = $started.Count
    $run = New-Measurement ($BudgetBytes - $script:used)
    try {
        if ($program -eq 'rsmagnet') { Measure-Rsmagnet $folder $torrent $run }
        else { Measure-QBittorrent $folder $torrent $run }
    } catch {
        # Without a sample the torrent was never added.
        if ($run.Samples.Count -eq 0) { $row.thrown = "failed start: $_" } else { $run.Ended = "$_" }
    } finally {
        for ($i = $before; $i -lt $started.Count; $i++) { Stop-Started $started[$i] }
        $row.adapter_bytes = (Get-Received) - $run.Before
        Remove-Folder $folder
    }
    if ($run.Ended -and -not (Test-Network)) { $row.thrown = 'network down' }
    $samples = $run.Samples
    if ($samples.Count) {
        $last = $samples[$samples.Count - 1]
        $row.client_bytes = ($samples | Measure-Object bytes -Maximum).Maximum
        $row.verified_bytes = $last.verified
        if ($null -ne $run.Done) {
            $row.done_s = [math]::Round($run.Done / 1000, 1)
            $row.verified_bytes = $torrent.Bytes
            $row.client_bytes = [math]::Max($row.client_bytes, $torrent.Bytes)
        }
        $row.first_peer_s = Get-When $samples { param($s) $s.peers -ge 1 }
        $row.ten_peers_s = Get-When $samples { param($s) $s.peers -ge 10 }
        foreach ($percent in 10, 50, 90) {
            $goal = $torrent.Bytes * $percent / 100
            $row["p$($percent)_s"] = Get-When $samples { param($s) $s.verified -ge $goal }
        }
        foreach ($second in 10, 30, 60) { $row["peers_$($second)s"] = Get-PeersAt $samples $second }
        $area = 0.0
        for ($i = 1; $i -lt $samples.Count; $i++) { $area += $samples[$i - 1].peers * ($samples[$i].ms - $samples[$i - 1].ms) }
        if ($last.ms) { $row.peers_mean = [math]::Round($area / $last.ms, 1) }
        $row.peers_max = ($samples | Measure-Object peers -Maximum).Maximum
        $samples | Export-Csv -NoTypeInformation -LiteralPath (Join-Path $Results "series\$($torrent.Name)-$round-$program.csv")
    }
    $row.ended = $run.Ended
    $row.build_seen = $run.Build
    $row.incoming_peers = $run.Incoming
    $script:used += [math]::Max($row.client_bytes, $row.adapter_bytes)

    # Addresses and counters out, so that equal reasons add up.
    $run.Drops | ForEach-Object {
        $reason = $_ -replace '^error managing peer: ', '' -replace '(\d{1,3}\.){3}\d{1,3}(:\d+)?', '<address>' `
            -replace '\[[0-9a-fA-F:.]+\]:\d+', '<address>' -replace 'Inflight requests.*', '' -replace '(?<!os error )\b\d+\b', 'N'
        $reason.Substring(0, [math]::Min(140, $reason.Length))
    } | Group-Object | ForEach-Object {
        [pscustomobject]@{ torrent = $torrent.Name; round = $round; program = $program; count = $_.Count; reason = $_.Name }
    } | Export-Csv -NoTypeInformation -Append -LiteralPath (Join-Path $Results 'drops.csv')

    Write-Host ("{0} {1} {2}: done {3} s, ended '{4}', {5} peers at most, {6:n0} MB in, {7:n2} GB used{8}" -f
        $torrent.Name, $round, $program, $row.done_s, $row.ended, $row.peers_max,
        ($row.adapter_bytes / 1e6), ($script:used / 1e9), $(if ($row.thrown) { ", thrown away: $($row.thrown)" } else { '' }))
    $row
}

# A pair that counts, or nothing: tried again once.
function Invoke-Pair($torrent, $round) {
    $order = @('rsmagnet', 'qbittorrent')
    if ($round % 2 -eq 0) { [array]::Reverse($order) }
    foreach ($attempt in 1..2) {
        if ($script:used + 2 * $torrent.Bytes * $overhead -gt $BudgetBytes) {
            Write-Host "$($torrent.Name) $($round): no room in the budget for a pair"
            return
        }
        $rows = @()
        foreach ($program in $order) {
            $row = Invoke-Run $torrent $round $program
            $rows += $row
            if ($row.thrown) { break }
        }
        $reason = @($rows | ForEach-Object { $_.thrown } | Where-Object { $_ }) -join ''
        foreach ($row in $rows) {
            $row.thrown = $reason
            [pscustomobject]$row | Export-Csv -NoTypeInformation -Append -LiteralPath (Join-Path $Results 'runs.csv')
        }
        if (-not $reason) { return }
    }
}

function Format-Spread($values, $format) {
    if (-not @($values).Count) { return '-' }
    $spread = Get-Spread $values
    "{0:$format} ({1:$format}-{2:$format})" -f $spread.Median, $spread.Lowest, $spread.Highest
}

function Write-Summary {
    $file = Join-Path $Results 'runs.csv'
    if (-not (Test-Path -LiteralPath $file)) { return }
    $rows = @(Import-Csv -LiteralPath $file | Where-Object { -not $_.thrown })
    $limit = $LimitMinutes * 60
    $pairs = @($rows | Group-Object torrent, round | Where-Object { $_.Count -eq 2 } | ForEach-Object {
            $ours = $_.Group | Where-Object { $_.program -eq 'rsmagnet' }
            $theirs = $_.Group | Where-Object { $_.program -eq 'qbittorrent' }
            # A run that did not finish counts with the time limit.
            $a = if ($ours.done_s) { [double]$ours.done_s } else { $limit }
            $b = if ($theirs.done_s) { [double]$theirs.done_s } else { $limit }
            [pscustomobject]@{ torrent = $ours.torrent; ratio = $a / $b
                open = -not $ours.done_s -or -not $theirs.done_s }
        })
    $out = @('| Torrent | Pairs | rsmagnet time / qBittorrent time: median (lowest-highest) | Pairs with a run not finished |', '|---|---|---|---|')
    foreach ($name in @($torrents | ForEach-Object { $_.Name }) + 'all') {
        $of = @($pairs | Where-Object { $name -eq 'all' -or $_.torrent -eq $name })
        $out += "| $name | $($of.Count) | $(Format-Spread @($of | ForEach-Object ratio) '0.00') | $(@($of | Where-Object open).Count) |"
    }
    $columns = 'done_s', 'first_peer_s', 'ten_peers_s', 'p10_s', 'p50_s', 'p90_s', 'peers_10s', 'peers_30s', 'peers_60s', 'peers_mean', 'peers_max', 'incoming_peers'
    $out += @('', 'Median (lowest-highest) over the runs that reached the mark; the number of those runs after the colon.', '',
        "| Torrent | Program | $($columns -join ' | ') |", "|---|---|$('---|' * $columns.Count)")
    foreach ($torrent in $torrents) {
        foreach ($program in 'rsmagnet', 'qbittorrent') {
            $of = @($rows | Where-Object { $_.torrent -eq $torrent.Name -and $_.program -eq $program })
            $cells = foreach ($column in $columns) {
                $values = @($of | ForEach-Object { $_.$column } | Where-Object { $_ -ne '' })
                "$(Format-Spread $values '0.#'): $($values.Count)/$($of.Count)"
            }
            $out += "| $($torrent.Name) | $program | $($cells -join ' | ') |"
        }
    }
    $drops = Join-Path $Results 'drops.csv'
    if (Test-Path -LiteralPath $drops) {
        $out += @('', '| Torrent | Peers of rsmagnet dropped | Reason |', '|---|---|---|')
        $out += Import-Csv -LiteralPath $drops | Group-Object torrent, reason | ForEach-Object {
            [pscustomobject]@{ torrent = $_.Group[0].torrent; reason = $_.Group[0].reason
                count = ($_.Group | ForEach-Object { [int]$_.count } | Measure-Object -Sum).Sum }
        } | Sort-Object torrent, @{ Expression = 'count'; Descending = $true } |
            ForEach-Object { "| $($_.torrent) | $($_.count) | $($_.reason.Replace('|', '/')) |" }
    }
    $all = @(Import-Csv -LiteralPath $file)
    $out += @('', "Runs: $($all.Count), of them thrown away: $(@($all | Where-Object thrown).Count). Downloaded so far: $($script:used) bytes.")
    $out | Set-Content -Encoding UTF8 -LiteralPath (Join-Path $Results 'summary.md')
}

if ($Only) {
    $names = @($Only.Split(',') | ForEach-Object Trim)
    $torrents = @($torrents | Where-Object { $names -contains $_.Name })
    if ($torrents.Count -ne $names.Count) { throw "no such torrent in: $Only" }
}
Assert-NoQBittorrent

$script:used = $UsedBytes
$watchdog = $null
$environment = $env:RSMAGNET_HOME
try {
    $watchdog = Initialize-Work
    New-Item -ItemType Directory -Force (Join-Path $Results 'series') | Out-Null
    Get-QBittorrent
    $speed = Build-Programs
    $adapter = Get-Adapter
    Write-Host "results: $Results; adapter: $adapter"
    foreach ($torrent in $torrents) { $script:used += Get-Torrent $torrent $work }
    $start = Get-Date
    foreach ($round in 1..$Rounds) {
        $smallest = ($torrents | ForEach-Object { $_.Bytes } | Measure-Object -Minimum).Minimum
        if ($script:used + 2 * $smallest * $overhead -gt $BudgetBytes) { break }
        $due = $start.AddMinutes(($round - 1) * $RoundMinutes)
        if ((Get-Date) -lt $due) {
            Write-Host "round $round starts at $($due.ToString('HH:mm'))"
            Start-Sleep -Seconds ([int]($due - (Get-Date)).TotalSeconds)
        }
        foreach ($torrent in $torrents) {
            Invoke-Pair $torrent $round
            Write-Summary
        }
    }
    Get-Content -LiteralPath (Join-Path $Results 'summary.md') -ErrorAction SilentlyContinue | Write-Host
    Write-Host "downloaded in total: $($script:used) bytes"
} finally {
    Clear-Work $watchdog
    $env:RSMAGNET_HOME = $environment
}
