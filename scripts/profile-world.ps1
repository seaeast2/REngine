#requires -Version 7.0
<#
.SYNOPSIS
    같은 경로를 2개 구역과 66개 구역에서 재생해 프레임 시간과 프로세스 메모리를 비교한다.
.EXAMPLE
    pwsh -File .\scripts\profile-world.ps1 -MemoryMiB 1024
#>
[CmdletBinding()]
param(
    [ValidateScript({ [double]::IsFinite($_) -and $_ -gt 0 })]
    [double] $MemoryMiB
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
if (-not $IsWindows) {
    throw '이 프로파일러는 Windows의 PeakWorkingSet64를 사용합니다.'
}

$root = Split-Path -Parent $PSScriptRoot
$editor = Join-Path $root 'target/release/rengine.exe'
if (-not (Test-Path -LiteralPath $editor -PathType Leaf)) {
    $editor = Join-Path $root 'rengine.exe'
}
if (-not (Test-Path -LiteralPath $editor -PathType Leaf)) {
    throw 'target/release/rengine.exe 또는 배포 폴더의 rengine.exe가 필요합니다.'
}

$folder = Join-Path $root 'target/profile' ([guid]::NewGuid().ToString('N'))
[void][System.IO.Directory]::CreateDirectory($folder)
$reportPath = Join-Path $folder 'report.json'
$hasMemoryLimit = $PSBoundParameters.ContainsKey('MemoryMiB')
$frameBudgetUs = 1000000.0 / 60
$timeoutMs = 600000L
$intervalMs = 50
$clock = [System.Diagnostics.Stopwatch]::StartNew()

function Invoke-REngineWorldProfile {
    param([Parameter(Mandatory)][int] $Zones)
    $arguments = @('benchmark', '--frames')
    if ($Zones -eq 66) { $arguments += '--expanded' }
    $stdout = Join-Path $folder "$Zones-zones.stdout.json"
    $stderr = Join-Path $folder "$Zones-zones.stderr.log"
    $peak = 0L
    $samples = 0
    if ($clock.ElapsedMilliseconds -ge $timeoutMs) { throw '두 실행의 합계가 10분을 초과했습니다.' }

    $start = @{
        FilePath = $editor
        ArgumentList = $arguments
        WorkingDirectory = $root
        WindowStyle = 'Hidden'
        RedirectStandardOutput = $stdout
        RedirectStandardError = $stderr
        PassThru = $true
    }
    $process = Start-Process @start
    try {
        while ($true) {
            $process.Refresh()
            if ($process.HasExited) { break }
            # 종료된 프로세스에서는 작업 집합 정보를 다시 읽을 수 없다.
            try {
                $peak = [Math]::Max($peak, $process.PeakWorkingSet64)
                $samples++
            }
            catch {
                if ($process.HasExited) { break }
                throw
            }
            $remaining = $timeoutMs - $clock.ElapsedMilliseconds
            if ($remaining -le 0) { throw "$Zones 구역 측정 도중 합계 10분을 초과했습니다." }
            if ($process.WaitForExit([int][Math]::Min([long]$intervalMs, $remaining))) { break }
        }
        # 시간 제한 버전은 비동기 출력 리디렉션이 끝나기 전에 반환될 수 있다.
        $process.WaitForExit()
        if ($process.ExitCode -ne 0) {
            throw "$Zones 구역 벤치마크 종료 코드 $($process.ExitCode). 오류 로그 $stderr"
        }
    }
    finally {
        try {
            if (-not $process.HasExited) {
                try { $process.Kill($true) }
                catch { if (-not $process.HasExited) { throw } }
            }
        }
        finally { $process.Dispose() }
    }
    if ($samples -eq 0 -or $peak -le 0) { throw "$Zones 구역의 작업 집합을 측정하지 못했습니다." }

    $data = Get-Content -LiteralPath $stdout -Raw -Encoding utf8 |
        ConvertFrom-Json -AsHashtable -NoEnumerate -Depth 100
    if ($data -isnot [System.Collections.IDictionary]) { throw "JSON 객체가 필요합니다. $stdout" }
    foreach ($key in 'zones','actors','frames','controls_hash','events_hash','phase',
                     'warmup_ms','p95_frame_us','frames_over_60hz','transitions') {
        if (-not $data.Contains($key) -or $null -eq $data[$key]) {
            throw "$Zones 구역 결과에서 $key 필드가 누락됐습니다. $stdout"
        }
    }
    foreach ($key in 'zones','actors','frames','warmup_ms','p95_frame_us','frames_over_60hz') {
        if ($data[$key] -is [string] -or $data[$key] -is [bool] -or
            -not [double]::IsFinite([double]$data[$key]) -or [double]$data[$key] -lt 0) {
            throw "$Zones 구역의 측정값 $key 필드가 올바르지 않습니다. $stdout"
        }
    }
    if ($data.zones -ne $Zones -or $data.transitions -isnot [array] -or
        [string]::IsNullOrWhiteSpace($data.controls_hash) -or [string]::IsNullOrWhiteSpace($data.events_hash)) {
        throw "$Zones 구역의 구역 수, 전환 기록 또는 해시가 올바르지 않습니다. $stdout"
    }

    [pscustomobject]@{
        arguments = $arguments
        result = $data
        samples = $samples
        peak_working_set_bytes = $peak
        peak_working_set_mib = [Math]::Round($peak / 1MB, 3)
        p95_60hz_met = $data.p95_frame_us -le $frameBudgetUs
        memory_limit_met = if ($hasMemoryLimit) { $peak / 1MB -le $MemoryMiB } else { $null }
        stdout = $stdout
        stderr = $stderr
    }
}

$report = [ordered]@{
    started_utc = [DateTime]::UtcNow.ToString('o')
    executable = $editor
    poll_interval_ms = $intervalMs
    timeout_ms = $timeoutMs
    p95_budget_us = $frameBudgetUs
    memory_limit_mib = if ($hasMemoryLimit) { $MemoryMiB } else { $null }
    runs = @()
    checks = $null
    comparable = $false
    error = $null
}
try {
    foreach ($zones in 2,66) {
        $report.runs += Invoke-REngineWorldProfile -Zones $zones
    }
    $base = $report.runs[0].result
    $expanded = $report.runs[1].result
    $report.checks = [ordered]@{
        controls_hash_match = $base.controls_hash -ceq $expanded.controls_hash
        events_hash_match = $base.events_hash -ceq $expanded.events_hash
        frames_match = $base.frames -eq $expanded.frames -and $base.frames -gt 0
        both_won = $base.phase -ceq 'won' -and $expanded.phase -ceq 'won'
    }
    $report.comparable = $report.checks.Values -notcontains $false
    if (-not $report.comparable) {
        throw '입력, 이벤트, 프레임 수 또는 승리 조건 검증에 실패했습니다. report.json의 checks를 확인하세요.'
    }
}
catch {
    $report.error = $_.Exception.Message
    throw
}
finally {
    $report['elapsed_ms'] = $clock.ElapsedMilliseconds
    $report | ConvertTo-Json -Depth 100 | Set-Content -LiteralPath $reportPath -Encoding utf8NoBOM
    if ($report.runs.Count) {
        $report.runs | ForEach-Object {
            [pscustomobject]@{
                Zones = $_.result.zones
                Actors = $_.result.actors
                Frames = $_.result.frames
                Phase = $_.result.phase
                WarmupMs = $_.result.warmup_ms
                P95Us = $_.result.p95_frame_us
                Over60Hz = $_.result.frames_over_60hz
                P95Met = $_.p95_60hz_met
                PeakMiB = $_.peak_working_set_mib
                MemoryMet = if ($hasMemoryLimit) { $_.memory_limit_met } else { 'N/A' }
            }
        } | Format-Table -AutoSize | Out-String -Width 160 | Write-Host
    }
    Write-Host "측정 보고서 $reportPath"
}
