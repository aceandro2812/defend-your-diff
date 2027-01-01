param(
    [switch] $SkipBuild,
    [switch] $Installer,
    [string] $InnoSetup,
    [string] $Toolchain = 'stable-x86_64-pc-windows-msvc'
)
$ErrorActionPreference = 'Stop'
$repo = Split-Path $PSScriptRoot
$out = Join-Path $repo 'dist'
$package = Join-Path $out 'DefendYourDiff'
$cargo = (Get-Command cargo -ErrorAction SilentlyContinue).Source
if (-not $cargo) { $cargo = Join-Path $env:USERPROFILE '.cargo\bin\cargo.exe' }
$node = (Get-Command node -ErrorAction Stop).Source
$nodeVersion = & $node --version
if ($Installer -and -not $InnoSetup) {
    $InnoSetup = (Get-Command ISCC.exe -ErrorAction SilentlyContinue).Source
    if (-not $InnoSetup) {
        $InnoSetup = Join-Path ${env:ProgramFiles(x86)} 'Inno Setup 6\ISCC.exe'
    }
}
if ($Installer -and -not (Test-Path -LiteralPath $InnoSetup -PathType Leaf)) {
    throw 'Install Inno Setup 6 or pass -InnoSetup with the path to ISCC.exe.'
}
if (-not $SkipBuild) {
    & $cargo "+$Toolchain" build --release --locked --manifest-path (Join-Path $PSScriptRoot 'Cargo.toml')
    if ($LASTEXITCODE -ne 0) { throw 'Desktop build failed.' }
}
foreach ($directory in @($package, "$package\runtime", "$package\engine", "$package\models", "$out\downloads")) {
    New-Item -ItemType Directory -Path $directory -Force | Out-Null
}
Copy-Item (Join-Path $PSScriptRoot 'target\release\defend-your-diff.exe') "$package\DefendYourDiff.exe"
Copy-Item $node "$package\runtime\node.exe"
Invoke-WebRequest -UseBasicParsing "https://raw.githubusercontent.com/nodejs/node/$nodeVersion/LICENSE" -OutFile "$package\runtime\LICENSE"
Copy-Item "$repo\src\*.js" "$package\engine"
Copy-Item "$repo\package.json" "$package\engine\package.json"
Copy-Item "$PSScriptRoot\Install.ps1", "$PSScriptRoot\Install.cmd" $package
$download = 'https://huggingface.co/TelegramMessenger/TinyASR/resolve/688bb321efd4609a4ff1378647faba0a6ce4e48e'
Invoke-WebRequest -UseBasicParsing "$download/LICENSE" -OutFile "$package\models\LICENSE"
Invoke-WebRequest -UseBasicParsing 'https://raw.githubusercontent.com/dkaraush/tinyasr/82df8aaa266baacd80f54f80459028dd24e55b31/LICENSE' -OutFile "$package\models\TinyASR-LICENSE"

$assets = @(
    @{ Name = 'en-ru-uk.tzf'; Hash = '5215d4e6c90b9c119f1267862d83833ba5b6ea9c28c5df4ebefe4265e26f2f53' },
    @{ Name = 'silero_vad.onnx'; Hash = '4f4fd094f7d05a852d037c5c190c91fd2c0b87047f4f788da63ad7322e7fbc13' }
)
foreach ($asset in $assets) {
    $compressed = Join-Path $out "downloads\$($asset.Name).gz"
    if (-not (Test-Path -LiteralPath $compressed)) {
        Invoke-WebRequest -UseBasicParsing "$download/models/$($asset.Name).gz" -OutFile $compressed
    }
    if ((Get-FileHash -LiteralPath $compressed -Algorithm SHA256).Hash -ne $asset.Hash) {
        throw "TinyASR download hash mismatch for $($asset.Name)."
    }
    $inputStream = [IO.File]::OpenRead($compressed)
    try {
        $gzip = New-Object IO.Compression.GZipStream($inputStream, [IO.Compression.CompressionMode]::Decompress)
        try {
            $outputStream = [IO.File]::Create((Join-Path $package "models\$($asset.Name)"))
            try { $gzip.CopyTo($outputStream) } finally { $outputStream.Dispose() }
        } finally { $gzip.Dispose() }
    } finally { $inputStream.Dispose() }
}

if ($Installer) {
    $manifest = Join-Path $PSScriptRoot 'Cargo.toml'
    $metadataJson = & $cargo "+$Toolchain" metadata --locked --format-version 1 --filter-platform x86_64-pc-windows-msvc --manifest-path $manifest
    if ($LASTEXITCODE -ne 0) { throw 'Could not collect Rust dependency metadata.' }
    $metadata = $metadataJson | ConvertFrom-Json
    $licenses = Join-Path $package 'licenses'
    New-Item -ItemType Directory -Path $licenses -Force | Out-Null
    $index = foreach ($dependency in $metadata.packages | Where-Object { $_.source }) {
        $label = "$($dependency.name)-$($dependency.version)"
        " - $label | $($dependency.license) | $($dependency.repository)"
        $dependencyRoot = Split-Path $dependency.manifest_path
        $notices = Get-ChildItem -LiteralPath $dependencyRoot -File -Recurse |
            Where-Object { $_.Name -match '^(LICENSE|LICENCE|COPYING|NOTICE)([._-]|$)' }
        foreach ($notice in $notices) {
            $relative = $notice.FullName.Substring($dependencyRoot.Length + 1)
            $destination = Join-Path (Join-Path $licenses $label) $relative
            New-Item -ItemType Directory -Path (Split-Path $destination) -Force | Out-Null
            Copy-Item -LiteralPath $notice.FullName -Destination $destination
        }
    }
    $index | Set-Content -Encoding UTF8 (Join-Path $licenses 'Rust dependencies.txt')
    $appVersion = ($metadata.packages | Where-Object { $_.manifest_path -eq $manifest }).version
    if (-not $appVersion) { throw 'Could not resolve the desktop version.' }
    & $InnoSetup "/DAppVersion=$appVersion" (Join-Path $PSScriptRoot 'DefendYourDiff.iss')
    if ($LASTEXITCODE -ne 0) { throw 'Installer build failed.' }
    Write-Output (Join-Path $out 'DefendYourDiff-Setup-x64.exe')
} else {
    Compress-Archive -Path $package -DestinationPath (Join-Path $out 'DefendYourDiff-Windows.zip') -Force
    Write-Output (Join-Path $out 'DefendYourDiff-Windows.zip')
}
