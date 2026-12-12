#Requires -Version 7.0
# Local example. No package contents, external model calls or network downloads.
param(
    [string]$Warehouse = 'D:\Works\Unity\Warehouse',
    [string]$Project = 'Projects/HarvestLane'
)
$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent $PSScriptRoot
$re = Join-Path $repo 'target/release/rengine.exe'
if (-not (Test-Path -LiteralPath $re)) { $re = Join-Path $repo 'rengine.exe' }
$Project = [IO.Path]::GetFullPath($Project, (Get-Location).Path)
if (Test-Path -LiteralPath $Project) { throw "Choose an unused project path. $Project already exists." }
$pumpkins = Join-Path $Warehouse 'Synty/POLYGON_Pumpkins_Unity_Package_2020_3.unitypackage'
$village = Join-Path $Warehouse 'ANIMPIC STUDIO/Poly - Lite Halloween Pack.zip'
$sound = Join-Path $Warehouse 'SFX/inventorysfxbundle_audio.zip'
foreach ($source in $re,$pumpkins,$village,$sound) {
    if (-not (Test-Path -LiteralPath $source -PathType Leaf)) { throw "Missing file $source" }
}
$palette = 'POLY - Lite Halloween Pack.unitypackage!/Assets/POLYGON-LiteHalloweenPack/Textures/Polygon_Texture_vol2.png'
$ops = [Collections.Generic.List[object]]::new()
$ids = @{}
function Add-HarvestAsset([string]$Name, [string]$Source, [string]$Search, [string[]]$Options) {
    $item = & $re unity import $Source $Project --stage --limit 1 --search $Search @Options | ConvertFrom-Json
    if ($LASTEXITCODE -ne 0 -or $item.imported -ne 1) { throw "Import failed for $Name" }
    $asset = $item.items[0]
    $ids[$Name] = $asset.id
    $ops.Add(@{op='import_asset';value=@{id=$asset.id;path=$asset.path;tags=@('unity',$Name,$asset.source);
        license='user supplied; terms unverified'}})
}
foreach ($key in 'Barrel','Bush_01','Fence_01','Hous_09','Road_01','Tree_01','Basket') {
    Add-HarvestAsset $key $village "$key.fbx" @('--kind','model','--texture',$palette,'--pivot','ground')
}
Add-HarvestAsset 'glow' $pumpkins 'Lanturn_01.fbx' @('--kind','model')
Add-HarvestAsset 'smile' $pumpkins 'Lanturn_02.fbx' @('--kind','model')
Add-HarvestAsset 'pickup' $sound 'BagClose1.mp3' @('--kind','audio')

$actors = [Collections.Generic.List[object]]::new()
function Add-HarvestProp([string]$Model,[double]$X,[double]$Y,[double]$Z,[double]$Scale,[double]$Yaw=0) {
    $actors.Add(@{id="decoration-$($actors.Count)";kind='prop';pos=@($X,$Y,$Z);size=@($Scale,$Scale,$Scale);
        asset=$ids[$Model];color='#ffffff';yaw=$Yaw})
}
$actors.Add(@{id='hero';kind='player';pos=@(0,0.8,0);size=@(0.8,1.6,0.8)})
$actors.Add(@{id='field';kind='prop';pos=@(0,-0.23,-12);size=@(95,0.4,88);color='#504761'})
$actors.Add(@{id='gate';kind='exit';pos=@(0,1.6,-18);size=@(3.4,3.2,0.25);color='#ffce76'})
foreach ($side in -1,1) {
    $actors.Add(@{id="wall$side";kind='solid';pos=@(($side*3.25),-0.01,-8);size=@(0.3,0.1,30);color='#88624a'})
    foreach ($i in 0..5) {
        $z = -1 - 4*$i
        Add-HarvestProp 'Fence_01' ($side*3.35) 0 $z 1 90
        Add-HarvestProp 'Bush_01' ($side*2.92) 0 ($z-0.9) 0.82 (37*$i)
        Add-HarvestProp 'Tree_01' ($side*(4.3+$i%3)) 0 ($z+1.5) (0.9+0.15*($i%3)) ($i*72)
        Add-HarvestProp 'glow' ($side*2.48) 0.25 ($z-0.12) 0.5 (90-30*$side)
    }
    foreach ($z in -4,-14,-25) { Add-HarvestProp 'Hous_09' ($side*10) 0 $z 0.7 (90*$side) }
    Add-HarvestProp 'Barrel' ($side*1.95) 0 -5 1.1
    Add-HarvestProp 'Basket' ($side*1.75) 0 -5.9 1.2
    Add-HarvestProp 'Barrel' ($side*2.1) 0 -16 1.15
}
foreach ($i in 0..7) { Add-HarvestProp 'Road_01' 0 -0.44 (2-4*$i) 1 }
foreach ($n in 1..3) {
    $key=if ($n -eq 2) {'smile'} else {'glow'}
    $actors.Add(@{id="relay-$n";kind='goal';asset=$ids[$key];color='#ffffff';pos=@((0.45*($n-2)),1.2,(-4.5*$n));size=@(1.15,1.15,1.15);yaw=90})
}
$ops.Add(@{op='set';path='/actors';value=$actors})
$ops.Add(@{op='set';path='/time_limit';value=35})
$ops.Add(@{op='set';path='/background';value='#625884'})
$ops.Add(@{op='set';path='/rules';value=@(
    @{on='start';actions=@(@{op='message';text='W로 골목을 따라 이동하세요'})}
    @{on='goal';actions=@(@{op='sound';id=$ids['pickup']},@{op='effect';id='sparks';target='hero'},@{op='message';text='호박등을 모았습니다'})}
    @{on='goal';source='relay-3';actions=@(@{op='message';text='불빛을 따라 노란 문으로 이동하세요'})}
)})
$ops.Add(@{op='set';path='/ui';value=@(
    @{id='counter';phase='playing';rect=@(0.025,0.04,0.21,0.075);text='호박등    {goals} / {total}';font_size=23;color='#ffdc91';background='#21182eea'}
    @{id='time';phase='playing';rect=@(0.80,0.04,0.175,0.075);text='남은 시간   {time}';font_size=21;color='#fff6ed';background='#21182eea'}
    @{id='guide';phase='playing';rect=@(0.28,0.875,0.44,0.073);text='{message}';font_size=21;color='#fff6ed';background='#21182eec'}
)})
$ops.Add(@{op='set';path='/replay/expect';value=@('start','goal:relay-1','goal:relay-2','goal:relay-3','exit:gate','won')})
$plan = @{title='호박등 골목';template='first_person';goals=3;operations=$ops} | ConvertTo-Json -Depth 16
$design=Join-Path $Project 'Harvest.md'
@('# 호박등 골목','','35초 안에 골목의 호박등 세 개를 모아 노란 문까지 간다. 수집할 때마다 가방 소리가 난다.','','```rengine',$plan,'```') |
    Set-Content -LiteralPath $design -Encoding utf8
$result = & $re create $design $Project --offline | ConvertFrom-Json -Depth 100
if ($LASTEXITCODE -ne 0 -or $result.package.verified.phase -ne 'won') { throw 'Sample replay failed' }
[pscustomobject]@{Project=$Project;Game=$result.package.executable;Replay=$result.package.verified.phase;Captures=$result.evidence.capture_status}
