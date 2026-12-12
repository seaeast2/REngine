#Requires -Version 7.0
<#
    Smoke test a built editor without calling an external model. Each run gets a
    fresh workspace and retains the reports and packages for inspection.
#>
param(
    [ValidateSet('release','debug')] [string]$Profile = 'release',
    [switch]$SkipGpu
)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$editor = Join-Path $root "target/$Profile/rengine.exe"
if ($Profile -eq 'release' -and -not (Test-Path -LiteralPath $editor -PathType Leaf)) {
    $editor = Join-Path $root 'rengine.exe'
}
if (-not (Test-Path -LiteralPath $editor -PathType Leaf)) { throw "Build the $Profile editor first" }
$work = Join-Path $root ('target/smoke/' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $work | Out-Null
function Invoke-EditorJson([string[]]$CommandArguments) {
    $json = & $editor @CommandArguments
    if ($LASTEXITCODE -ne 0) { throw "Editor command failed $($CommandArguments[0])" }
    $json | ConvertFrom-Json -Depth 100
}
$reports = foreach ($name in 'signal','courier','chimes') {
    $project = Join-Path $work $name
    $create = @('create',(Join-Path $root "examples/$name.md"),$project,'--offline')
    if ($SkipGpu) { $create += '--no-capture' }
    $result = Invoke-EditorJson $create
    if ($result.status -ne 'replay_passed' -or $result.codex_attempts -ne 0 -or
        $result.package.verified.phase -ne 'won' -or
        $result.package.revision -ne $result.revision -or
        $result.package.profile -ne $Profile -or
        -not (Test-Path -LiteralPath $result.preview)) { throw "$name failed offline verification" }
    if (-not $SkipGpu) {
        if ($result.evidence.capture_status -ne 'captured' -or
            $result.evidence.observations.Count -ne 3) { throw "$name capture failed" }
        foreach ($sample in $result.evidence.observations) {
            if ($sample.tick -ne $sample.frame.observed_tick -or
                $sample.frame.revision -ne $result.revision -or
                -not (Test-Path -LiteralPath $sample.frame.path)) { throw "Mismatched $name frame" }
            if ($sample.frame.hud_warnings.Count) { Write-Warning "Check $($sample.frame.path) for low contrast text" }
        }
    }
    $result | ConvertTo-Json -Depth 100 | Set-Content -LiteralPath (Join-Path $work "$name.json") -Encoding utf8
    [pscustomobject]@{Game=$result.package.game; Replay=$result.package.verified.phase; Frames=$result.evidence.observations.Count; Executable=$result.package.executable}
}
$reports | Format-Table -AutoSize -Wrap
$benchmark = Invoke-EditorJson @('benchmark')
if (-not $benchmark.same_outcome -or -not $benchmark.expanded.checkpoint.restored -or
    $benchmark.expanded.result.phase -ne 'won') { throw "Streaming or save/restore regression" }
$benchmark | ConvertTo-Json -Depth 100 | Set-Content -LiteralPath (Join-Path $work 'benchmark.json') -Encoding utf8
if (-not $SkipGpu) {
    & $editor studio --project (Join-Path $work 'chimes') --screenshot (Join-Path $work 'studio.png')
    if ($LASTEXITCODE -ne 0) { throw 'Launcher failed to render' }
    $shot = Invoke-EditorJson @('capture',(Join-Path $work 'signal'),'12','--review','--focus','relay-1')
    if (-not (Test-Path -LiteralPath $shot.file)) { throw 'Review frame missing' }

    # Same candidate, tick and camera in both runs. One answer includes real pixels.
    $lab = Join-Path $work 'view-test'
    $base = Invoke-EditorJson @('example','first_person',$lab)
    $ops = @(
        @{op='add'; collection='actors'; value=@{id='bulkhead';kind='solid';pos=@(0,1,-2);size=@(3,5,1)}}
        @{op='add'; collection='ui'; value=@{id='counter';phase='playing';rect=@(0.02,0.02,0.34,0.07);
            text='SIGNALS   {goals} / {total}';font_size=24;color='#10213a';background='#10213a'}}
    )
    function Invoke-LabTool([string]$Name, [hashtable]$Payload) {
        $json = $Payload | ConvertTo-Json -Compress -Depth 20 | & $editor call $lab $Name -
        if ($LASTEXITCODE -ne 0) { throw "View test failed $Name" }
        $json | ConvertFrom-Json -Depth 100
    }
    $plan = Invoke-LabTool plan_changes @{base_revision=$base.revision;operations=$ops}
    $modes = foreach ($capture in $false,$true) {
        $answer = Invoke-LabTool observe_view @{candidate=$plan.candidate;tick=2;capture=$capture}
        $view = $answer.result
        $relay = $view.objects | Where-Object id -eq 'relay-1'
        $wall = $view.objects | Where-Object id -eq 'bulkhead'
        $counter = $view.hud | Where-Object id -eq 'counter'
        if (-not $relay.occlusion.fully_blocked -or $relay.occlusion.blockers.bulkhead -ne 5 -or
            -not $wall.clipped -or -not $counter.text -or $counter.clipped) { throw 'Projection regression' }
        if ($capture -and 'counter' -notin $view.frame.hud_warnings.id) { throw 'Missing low contrast warning' }
        [pscustomobject]@{Capture=$capture;Candidate=$plan.candidate;Sight=$relay.occlusion;
            WallClipped=$wall.clipped;Counter=$counter;Frame=$view.frame}
    }
    $ops += @(
        @{op='translate';ids=@('bulkhead');by=@(3.5,0,0)}
        @{op='set';collection='ui';id='counter';path='/color';value='#96f6d6'}
    )
    $repair = Invoke-LabTool plan_changes @{base_revision=$base.revision;operations=$ops}
    $fixed = (Invoke-LabTool observe_view @{candidate=$repair.candidate;tick=2;capture=$true}).result
    $sight = ($fixed.objects | Where-Object id -eq 'relay-1').occlusion
    if ($sight.clear -ne 5 -or $fixed.frame.hud_warnings.Count) { throw 'Visual recovery failed' }
    $applied = Invoke-LabTool apply_changes @{candidate=$repair.candidate}
    if ($applied.phase -ne 'won') { throw 'Replay failed after visual recovery' }
    @{before=$modes;after=@{frame=$fixed.frame;sight=$sight;replay=$applied}} | ConvertTo-Json -Depth 30 |
        Set-Content -LiteralPath (Join-Path $work 'view-test.json') -Encoding utf8
}
Write-Output "Verified packages and reports in $work"
