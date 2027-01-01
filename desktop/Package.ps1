param([switch] $SkipBuild, [string] $Toolchain = 'stable-x86_64-pc-windows-msvc')
$ErrorActionPreference = 'Stop'
$repo = Split-Path $PSScriptRoot
$out = Join-Path $repo 'dist'
$package = Join-Path $out 'DefendYourDiff'
$cargo = (Get-Command cargo -ErrorAction SilentlyContinue).Source
if (-not $cargo) { $cargo = Join-Path $env:USERPROFILE '.cargo\bin\cargo.exe' }
$node = (Get-Command node -ErrorAction Stop).Source
$nodeVersion = & $node --version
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

Compress-Archive -Path $package -DestinationPath (Join-Path $out 'DefendYourDiff-Windows.zip') -Force
Write-Output (Join-Path $out 'DefendYourDiff-Windows.zip')
