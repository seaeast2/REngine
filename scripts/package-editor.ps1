#Requires -Version 7.0
# Build a local Windows bundle. Copy only the listed inputs, never generated projects.
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$exe = Join-Path $root 'target/release/rengine.exe'
if (-not (Test-Path -LiteralPath $exe -PathType Leaf)) { throw "Run cargo build --release --locked first" }
$work = Join-Path $root ('target/portable/' + [guid]::NewGuid().ToString('N'))
$folder = Join-Path $work 'REngine Editor'
$zip = Join-Path $work 'REngine-Editor-Windows.zip'
$files = @(
    'README.md',
    'examples/brief.md','examples/revise.md','examples/signal.md','examples/courier.md','examples/chimes.md',
    'docs/ai-first-game-engine-design.md','docs/editor-workflow.md','docs/gameplay.md','docs/jobs.md','docs/unity-import.md',
    'docs/motion.md','docs/navigation.md','docs/preview.md','docs/terrain.md','docs/viewport.md',
    'docs/ai-provider-manager.md','docs/ai-live-play.md','docs/autoplay.md','docs/warehouse-arcade.md',
    'docs/screens/ai-live-play.png','docs/screens/live-preview.png',
    'docs/screens/live-before.png','docs/screens/live-after.png','examples/live-play.md',
    'docs/screens/ai-provider-manager.png','docs/screens/autoplay-studio.png',
    'scripts/autoplay_examples.py',
    'docs/screens/launcher.png','docs/screens/review.png','docs/screens/delivery.png','docs/screens/chimes.png',
    'scripts/verify-editor.ps1','scripts/profile-world.ps1','scripts/create-unity-harvest.ps1',
    'docs/phases/phase-0.md','docs/phases/phase-1.md','docs/phases/phase-2.md',
    'docs/phases/phase-3.md','docs/phases/phase-4.md','docs/phases/phase-5.md'
)
New-Item -ItemType Directory -Path $folder | Out-Null
Copy-Item -LiteralPath $exe -Destination $folder
foreach ($file in $files) {
    $destination = Join-Path $folder $file
    [IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($destination)) | Out-Null
    Copy-Item -LiteralPath (Join-Path $root $file) -Destination $destination
}
$editor = Join-Path $folder 'rengine.exe'
$api = & $editor tools | ConvertFrom-Json
if ($LASTEXITCODE -ne 0 -or -not $api) { throw 'Bundled editor could not enumerate tools' }
[IO.Compression.ZipFile]::CreateFromDirectory($folder, $zip, [IO.Compression.CompressionLevel]::Optimal, $true)
$archive = [IO.Compression.ZipFile]::OpenRead($zip)
try {
    if ($archive.Entries.Count -ne $files.Count + 1) { throw 'Unexpected number of entries in the archive' }
    $entry = $archive.GetEntry('REngine Editor/rengine.exe')
    $reader = $entry.Open()
    try { $hash = (Get-FileHash -InputStream $reader -Algorithm SHA256).Hash }
    finally { $reader.Dispose() }
    if ($hash -ne (Get-FileHash -LiteralPath $exe -Algorithm SHA256).Hash) { throw 'Editor archive check failed' }
} finally { $archive.Dispose() }
[pscustomobject]@{ Editor=$editor; Zip=$zip; SHA256=(Get-FileHash -LiteralPath $zip).Hash }
