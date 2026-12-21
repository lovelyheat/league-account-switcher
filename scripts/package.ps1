# Builds the release ZIP the updater looks for. It publishes nothing.
#   pwsh scripts/package.ps1
# Run it from a clean checkout of the commit being tagged: the updater compares commits.
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
Set-Location $root

if (git status --porcelain) { throw 'Commit or stash your changes first, so the build matches its commit.' }
cargo build --release --locked -p switcher-app --target x86_64-pc-windows-msvc --target-dir target/package
if ($LASTEXITCODE) { throw 'The build failed.' }

$out = Join-Path $root 'publish'
$stage = Join-Path $out 'LeagueAccountSwitcher-win-x64'
$zip = "$stage.zip"
Remove-Item $stage, $zip -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory $stage | Out-Null

$assets = 'crates/switcher-app/assets'
Copy-Item 'target/package/x86_64-pc-windows-msvc/release/league-switcher.exe' "$stage/LeagueAccountSwitcher.exe"
Copy-Item "$assets/fonts/DMSans-OFL.txt" "$stage/DMSans-OFL.txt"
Copy-Item "$assets/flags/NOTICE.md" "$stage/Twemoji-NOTICE.md"
Compress-Archive "$stage/*" $zip

$info = (Get-Item "$stage/LeagueAccountSwitcher.exe").VersionInfo
"Version $($info.ProductVersion), commit $(git rev-parse --short HEAD)"
'{0:N1} MB  {1}' -f ((Get-Item $zip).Length / 1MB), $zip
"SHA-256 $((Get-FileHash $zip).Hash.ToLower())"
