param([switch]$SkipBuild)
$ErrorActionPreference = 'Stop'
Push-Location $PSScriptRoot
try {
    if (!$SkipBuild) {
        # Avoid embedding the developer's Windows user name in Rust diagnostics.
        $originalFlags = $env:CARGO_ENCODED_RUSTFLAGS
        try {
            $flags = @()
            if ($originalFlags) { $flags += $originalFlags }
            elseif ($env:RUSTFLAGS) { $flags += $env:RUSTFLAGS.Trim() -split '\s+' }
            $flags += "--remap-path-prefix=$env:USERPROFILE=/home/builder"
            $flags += "--remap-path-prefix=$PSScriptRoot=/src"
            $env:CARGO_ENCODED_RUSTFLAGS = $flags -join [char]31
            cargo rustc --release --locked -- -C target-feature=+crt-static
            if ($LASTEXITCODE) { throw "Error de compilación" }
        } finally {
            $env:CARGO_ENCODED_RUSTFLAGS = $originalFlags
        }
    }
    $target = Join-Path $PSScriptRoot "portable"
    $config = Join-Path $target "config"
    $null = New-Item -ItemType Directory -Path $config -Force
    Copy-Item -LiteralPath "target\release\league-profile.exe" -Destination (Join-Path $target "League Profile Tool.exe")
    Copy-Item -LiteralPath "LICENSE","README.md" -Destination $target
    $pathFile = Join-Path $config 'clientPath.txt'
    $defaultPath = 'C:\Riot Games\League of Legends'
    if (!(Test-Path -LiteralPath $pathFile)) {
        Set-Content -LiteralPath $pathFile -Value $defaultPath -Encoding ascii
    }
    # Gather attribution from locally cached runtime packages only.
    $used = cargo tree --offline --locked --edges normal --prefix none --format '{p}' | ForEach-Object { $_ -replace ' \(.*$','' } | Sort-Object -Unique
    if ($LASTEXITCODE) { throw "No se pudo consultar el árbol de dependencias" }
    $meta = cargo metadata --locked --offline --format-version 1 --filter-platform x86_64-pc-windows-msvc | ConvertFrom-Json
    if ($LASTEXITCODE) { throw "No se pudieron leer los metadatos" }
    $notices = [Text.StringBuilder]::new()
    $null = $notices.AppendLine("League Profile Tool · Dependencias de terceros")
    $seen = @{}
    foreach ($pkg in $meta.packages) {
        $id = "$($pkg.name) v$($pkg.version)"
        if ($id -notin $used -or $pkg.name -eq "league-profile") { continue }
        $null = $notices.AppendLine().AppendLine("=== $id ===").AppendLine("$($pkg.license)  $($pkg.repository)")
        $folder = Split-Path -Parent $pkg.manifest_path
        $noticesFiles = Get-ChildItem -LiteralPath $folder -File | Where-Object { $_.Name -match '^(LICENSE|LICENCE|NOTICE|COPYING|AUTHORS)([.-].*)?$' }
        if ($pkg.name -match '^(i-)?slint' -and (Test-Path -LiteralPath (Join-Path $folder 'LICENSES'))) {
            $noticesFiles = @(Get-ChildItem -LiteralPath (Join-Path $folder 'LICENSES') -File -Filter '*Royalty*')
        }
        foreach ($f in $noticesFiles) {
            $contents = [IO.File]::ReadAllText($f.FullName)
            if ($seen.ContainsKey($contents)) {
                $null = $notices.AppendLine("$($f.Name) = $($seen[$contents])")
            } else {
                $seen[$contents] = "$id / $($f.Name)"
                $null = $notices.AppendLine($f.Name).AppendLine($contents)
            }
        }
    }
    [IO.File]::WriteAllText((Join-Path $target 'THIRD-PARTY.txt'),$notices.ToString())
    # Ship only the distributable files and a clean config, even after local use.
    $zipName = 'League-Profile-Tool-x64.zip'
    $stage = Join-Path $PSScriptRoot "target\dist\portable"
    $null = New-Item -ItemType Directory -Path (Join-Path $stage 'config') -Force
    $files = 'League Profile Tool.exe','LICENSE','README.md','THIRD-PARTY.txt'
    foreach ($file in $files) {
        Copy-Item -LiteralPath (Join-Path $target $file) -Destination $stage
    }
    Set-Content -LiteralPath (Join-Path $stage 'config\clientPath.txt') -Value $defaultPath -Encoding ascii
    Compress-Archive -LiteralPath $stage -DestinationPath $zipName -Force -CompressionLevel Optimal
    $hash = (Get-FileHash -LiteralPath $zipName -Algorithm SHA256).Hash.ToLowerInvariant()
    Set-Content -LiteralPath "$zipName.sha256" -Value "$hash  $zipName" -Encoding ascii
} finally {
    Pop-Location
}
