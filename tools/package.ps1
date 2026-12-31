# Build a local Windows x64 bundle from an explicit allowlist of game data.
param([ValidatePattern('^WinterRoads(-[a-zA-Z0-9]+)*$')][string]$Name = 'WinterRoads')
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Push-Location -LiteralPath $root
try {
    cargo build --locked --release --offline
    if ($LASTEXITCODE -ne 0) { throw 'Release build failed' }
    $metadata = cargo metadata --format-version 1 --offline --locked --filter-platform x86_64-pc-windows-msvc | ConvertFrom-Json
    if ($LASTEXITCODE -ne 0) { throw 'Cargo metadata failed' }
    $folder = Join-Path $root "dist/$Name"
    $files = @('README.md', 'CREDITS.md', 'DEVELOPMENT_STATUS.md', 'assets/models/tesla_m3_model.glb', 'assets/vehicles/model3.json', 'assets/textures/spruce.png')
    $files += @('bough','aggregate','powder','bark','leather') | ForEach-Object { "assets/textures/$_.png" }
    $files += @('ENGINE','SPRINT','HANDLING','IMPACTS','LIGHTING','CABIN','NIGHTFALL','WHITEOUT') | ForEach-Object { "docs/$_.md" }
    foreach ($path in $files) {
        $dest = Join-Path $folder $path
        New-Item -ItemType Directory -Force -Path (Split-Path -Parent $dest) | Out-Null
        Copy-Item -LiteralPath (Join-Path $root $path) -Destination $dest -Force
    }
    Copy-Item -LiteralPath (Join-Path $metadata.target_directory 'release/winter-roads.exe') -Destination $folder -Force
    $licenses = [Text.StringBuilder]::new()
    [void]$licenses.AppendLine('WINTER ROADS 0.1 | Rust dependency notices, Windows x64, including build tools')
    [void]$licenses.AppendLine('Source distributions of unmodified packages are linked under each entry. See the Apache License 2.0 text below for Apache-licensed packages.')
    $seen = @{}
    foreach ($pkg in ($metadata.packages | Where-Object source | Sort-Object name, version)) {
        $key = "$($pkg.name) $($pkg.version)"
        [void]$licenses.AppendLine("`n------- $key | $($pkg.license) -------")
        [void]$licenses.AppendLine("https://crates.io/api/v1/crates/$($pkg.name)/$($pkg.version)/download")
        [void]$licenses.AppendLine(($pkg.authors -join ', '))
        $path = Split-Path -Parent $pkg.manifest_path
        foreach ($notice in (Get-ChildItem -LiteralPath $path -File | Where-Object Name -Match '^(license|licence|notice|copying|copyright)')) {
            $hash = (Get-FileHash -LiteralPath $notice.FullName).Hash
            if ($seen.ContainsKey($hash)) {
                [void]$licenses.AppendLine("$($notice.Name) - see identical text at $($seen[$hash])")
            } else {
                $seen[$hash] = $key + ' ' + $notice.Name
                [void]$licenses.AppendLine($notice.Name)
                [void]$licenses.AppendLine([IO.File]::ReadAllText($notice.FullName))
            }
        }
    }
    [IO.File]::WriteAllText((Join-Path $folder 'THIRD_PARTY.txt'), $licenses.ToString())
    $zip = [IO.Compression.ZipFile]::Open((Join-Path $root ("dist/$Name-" + (Get-Date -Format 'yyyyMMdd-HHmmss') + '.zip')), 'Create')
    try {
        foreach ($path in ($files + @('winter-roads.exe','THIRD_PARTY.txt'))) {
            [void][IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zip, (Join-Path $folder $path), "$Name/$path")
        }
    } finally { $zip.Dispose() }
    Get-ChildItem -LiteralPath (Join-Path $root 'dist') -Filter '*.zip' | Sort-Object LastWriteTime -Descending | Select-Object -First 1 FullName, Length
} finally { Pop-Location }
