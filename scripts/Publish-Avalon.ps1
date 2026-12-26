# Publish the two standalone Avalon previews from the local Avalon repository.
[CmdletBinding()]
param([string]$Source)
$parent = Split-Path $PSScriptRoot -Parent
if ((Split-Path $PSScriptRoot -Leaf) -eq 'scripts') {
    $dest = Join-Path (Split-Path $parent -Parent) 'Avalon-Latest'
    if (!$Source) { $Source = $parent }
} else {
    $dest = $parent
    if (!$Source) {
        $Source = Join-Path (Split-Path $dest -Parent) 'Avalon'
        if (!(Test-Path -LiteralPath (Join-Path $Source 'Cargo.toml'))) {
            $Source = Join-Path (Split-Path $dest -Parent) 'WINRUST'
        }
    }
}
$ErrorActionPreference = 'Stop'
if (!(Test-Path -LiteralPath $dest -PathType Container)) { throw 'Avalon-Latest is missing.' }
$release = Join-Path $Source 'target\release'
$files = [ordered]@{'rust-explorer.exe'='rust-explorer.exe'; 'topbar.exe'='Avalon Taskbar Preview.exe'}
$targets = @($files.Values | ForEach-Object { Join-Path $dest $_ })
if (Get-Process | Where-Object { $_.Path -in $targets }) { throw 'Close the Avalon testing build before publishing.' }
# Only publish the standalone previews. Never copy the ordinary taskbar executable here.
Push-Location -LiteralPath $Source
try {
    $argsForBuild=@('--locked','--offline','-p','rust-explorer','-p','topbar','--features','rust-explorer/shell-preview,topbar/shell-preview')
    cargo test @argsForBuild -- --test-threads=1
    if ($LASTEXITCODE -ne 0) { throw 'Tests failed. The existing Avalon preview stays available.' }
    cargo build --release @argsForBuild
    if ($LASTEXITCODE -ne 0) { throw 'Release build failed. The existing preview stays available.' }
} finally {
    Pop-Location
}
if ($env:CARGO_TARGET_DIR -or $env:CARGO_BUILD_TARGET) { throw 'Use the normal workspace target directory for this preview.' }
$stage = Join-Path $Source ('target\publish-'+[Guid]::NewGuid().ToString('N'))
[void](New-Item -ItemType Directory -Path $stage)
$todo = @()
foreach ($pair in $files.GetEnumerator()) {
    $src = Join-Path $release $pair.Key
    $live = Join-Path $dest $pair.Value
    $hash = (Get-FileHash -LiteralPath $src).Hash
    if ((Test-Path -LiteralPath $live) -and (Get-FileHash -LiteralPath $live).Hash -eq $hash) { continue }
    $tmp = Join-Path $stage $pair.Value
    Copy-Item -LiteralPath $src -Destination $tmp
    if ((Get-FileHash -LiteralPath $tmp).Hash -ne $hash) { throw "Copy failed: $tmp" }
    $todo += [PSCustomObject]@{ Path=$live; Temp=$tmp; Old=($tmp+'.previous'); Hash=$hash }
}
$done = @()
try {
    foreach ($file in $todo) {
        if (Test-Path -LiteralPath $file.Path) { [IO.File]::Replace($file.Temp, $file.Path, $file.Old) }
        else { [IO.File]::Move($file.Temp, $file.Path) }
        $done += $file
        if ((Get-FileHash -LiteralPath $file.Path).Hash -ne $file.Hash) { throw 'Verification failed' }
    }
} catch {
    foreach ($file in $done) {
        if (Test-Path -LiteralPath $file.Old) { [IO.File]::Replace($file.Old, $file.Path, $file.Temp) }
        else { [IO.File]::Move($file.Path,$file.Temp) }
    }
    throw
}
$shortcut = Join-Path $dest 'Open Avalon.lnk'
$exe = $targets[0]
$lnk=(New-Object -ComObject WScript.Shell).CreateShortcut($shortcut)
if ($lnk.TargetPath -ne $exe -or $lnk.Arguments -ne '--new-window') {
    $lnk.TargetPath=$exe
    $lnk.Arguments='--new-window'
    $lnk.Description='Open a fresh Avalon file manager window alongside Windows Explorer'
    $lnk.WorkingDirectory=$dest
    $lnk.IconLocation=$exe+',0'
    $lnk.Save()
}
"Published $($done.Count) changed executables in $dest"
