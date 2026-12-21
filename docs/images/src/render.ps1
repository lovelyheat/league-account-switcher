# Redraws the README images from the HTML here, with Microsoft Edge.
#   pwsh docs/images/src/render.ps1
# window.png is the app itself, from a debug build:
#   league-switcher --scene readme --settle --size 900x720 --theme dark --snap docs/images/src/window.png
$edge = "${env:ProgramFiles(x86)}\Microsoft\Edge\Application\msedge.exe"
$sizes = @{ app = '1200,790'; steps = '1200,558'; privacy = '1200,480'; tray = '1200,430'; download = '440,88' }
foreach ($name in $sizes.Keys) {
    $out = Join-Path (Split-Path $PSScriptRoot) "$name.png"
    $page = ([uri](Join-Path $PSScriptRoot "$name.html")).AbsoluteUri
    $options = '--headless=new', '--disable-gpu', '--hide-scrollbars', '--allow-file-access-from-files', '--force-device-scale-factor=2',
        '--default-background-color=00000000', "--window-size=$($sizes[$name])", "--user-data-dir=$env:TEMP\readme-art", "--screenshot=$out", $page
    Start-Process $edge $options -Wait -WindowStyle Hidden
}
