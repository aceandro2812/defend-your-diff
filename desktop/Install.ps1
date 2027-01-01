$ErrorActionPreference = 'Stop'
$destination = Join-Path $env:LOCALAPPDATA 'Programs\DefendYourDiff'
if ($PSScriptRoot -ne $destination) {
    New-Item -ItemType Directory -Path $destination -Force | Out-Null
    foreach ($item in @('DefendYourDiff.exe', 'runtime', 'engine', 'models')) {
        Copy-Item -LiteralPath (Join-Path $PSScriptRoot $item) -Destination $destination -Recurse -Force
    }
}
$exe = Join-Path $destination 'DefendYourDiff.exe'
$programs = [Environment]::GetFolderPath('Programs')
$shell = New-Object -ComObject WScript.Shell
$shortcut = $shell.CreateShortcut((Join-Path $programs 'Defend Your Diff.lnk'))
$shortcut.TargetPath = $exe
$shortcut.WorkingDirectory = $destination
$shortcut.Save()
Start-Process -FilePath $exe -WorkingDirectory $destination
