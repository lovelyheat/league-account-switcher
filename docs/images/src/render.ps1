# Redraws the README images with Microsoft Edge.
#   pwsh docs/images/src/render.ps1          redraw from the screenshots in shots/
#   pwsh docs/images/src/render.ps1 -Snap    retake those screenshots first
# -Snap needs a debug build of the app (cargo build -p switcher-app). Pass -App if it isn't in target/debug.
param(
    [switch] $Snap,
    [string] $App = (Join-Path $PSScriptRoot '../../../target/debug/league-switcher.exe')
)
$ErrorActionPreference = 'Stop'
$images = Split-Path $PSScriptRoot
$shots = Join-Path $PSScriptRoot 'shots'

if ($Snap) {
    if (-not (Test-Path $App)) { throw "No app at $App. Build it first: cargo build -p switcher-app" }
    $nicknames = '--script', (Join-Path $PSScriptRoot 'nicknames.json'), '--at', '3'
    $takes = [ordered]@{
        'app'       = @('--scene', 'readme', '--size', '820x616') + $nicknames
        'app-phone' = @('--scene', 'readme', '--size', '440x698') + $nicknames
        'switch'    = @('--scene', 'readme', '--size', '440x698', '--crop', 'account/demo-3') + $nicknames
        'add'       = @('--scene', 'add-account', '--size', '440x700', '--crop', 'add-form')
    }
    foreach ($take in $takes.GetEnumerator()) {
        $arguments = @($take.Value) + @('--settle', '--theme', 'dark', '--snap', (Join-Path $shots "$($take.Key).png"))
        & $App @arguments 2>$null
        if ($LASTEXITCODE) { throw "The app couldn't take $($take.Key).png." }
    }
}

$edge = "${env:ProgramFiles(x86)}\Microsoft\Edge\Application\msedge.exe"
$temp = Join-Path ([IO.Path]::GetTempPath()) "readme-art-$PID"

function Save-Page($name, $page, $width, $height, $query = '') {
    $out = Join-Path $images "$name.png"
    $url = ([uri](Join-Path $PSScriptRoot $page)).AbsoluteUri + $query
    # A fresh profile each time: an Edge still closing would otherwise take over the next page.
    $profileDir = Join-Path $temp $name
    $options = '--headless=new', '--disable-gpu', '--hide-scrollbars', '--allow-file-access-from-files',
        '--force-device-scale-factor=2', '--default-background-color=00000000', "--window-size=$width,$height",
        '--no-first-run',
        "--user-data-dir=`"$profileDir`"", "--screenshot=`"$out`"", "`"$url`""
    Remove-Item $out -ErrorAction SilentlyContinue
    # Wait for Edge itself, not for the helpers it can leave behind.
    $process = Start-Process $edge $options -WindowStyle Hidden -PassThru
    if (-not $process.WaitForExit(60000)) { $process.Kill($true) }
    if (-not (Test-Path $out)) { throw "Edge didn't draw $name.png." }
}

Save-Page 'app' 'app.html' 820 616
Save-Page 'app-phone' 'app-phone.html' 440 698
Save-Page 'add' 'add.html' 400 405
Save-Page 'switch' 'switch.html' 400 126
Save-Page 'tray' 'tray.html' 400 340
Save-Page 'download' 'download.html' 300 64

$badges = @(
    @('decay-ok', 'Decay 12d', 'ok'),
    @('decay-soon', 'Decay 2d', 'warning'),
    @('decay-today', 'Decay today', 'urgent'),
    @('decay-recheck', 'Recheck', 'warning'),
    @('decay-unknown', "Decay $([char]0x2014)", 'unknown')
)
foreach ($badge in $badges) {
    $name, $text, $kind = $badge
    Save-Page $name 'badge.html' 124 28 "?text=$([uri]::EscapeDataString($text))&kind=$kind"
}
Remove-Item $temp -Recurse -Force -ErrorAction SilentlyContinue
