# Installs prebuilt CI tools listed in scripts/ci/tools.toml, each checked against its SHA-256,
# into Cargo's bin directory: `install-tools.ps1 cargo-nextest cargo-hack`.
param([Parameter(ValueFromRemainingArguments = $true)][string[]]$Tools)
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'

$toolsFile = Join-Path $PSScriptRoot 'tools.toml'
$cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $HOME '.cargo' }
$binDir = Join-Path $cargoHome 'bin'

function Get-Field([string]$Section, [string]$Key) {
    $inside = $false
    foreach ($line in Get-Content $toolsFile) {
        if ($line -eq "[$Section]") { $inside = $true; continue }
        if ($line -match '^\[') { $inside = $false }
        if ($inside -and $line -match "^$Key\s*=\s*`"([^`"]*)`"") { return $Matches[1] }
    }
    return $null
}

if (-not $Tools -or $Tools.Count -eq 0) { throw 'usage: install-tools.ps1 <tool>...' }
New-Item -ItemType Directory -Force -Path $binDir | Out-Null

foreach ($tool in $Tools) {
    $url = Get-Field $tool 'windows-url'
    $sha = Get-Field $tool 'windows-sha256'
    if (-not $url -or -not $sha) { throw "$tool is not listed in $toolsFile" }
    $work = Join-Path ([System.IO.Path]::GetTempPath()) ([System.Guid]::NewGuid().ToString())
    New-Item -ItemType Directory -Path $work | Out-Null
    $archive = Join-Path $work ($url.Split('/')[-1])
    Invoke-WebRequest -UseBasicParsing -Uri $url -OutFile $archive
    $actual = (Get-FileHash -Algorithm SHA256 $archive).Hash.ToLowerInvariant()
    if ($actual -ne $sha) { throw "$archive has SHA-256 $actual, expected $sha" }
    if ($archive.EndsWith('.zip')) {
        Expand-Archive -Path $archive -DestinationPath $work
    } else {
        tar -xzf $archive -C $work
        if ($LASTEXITCODE -ne 0) { throw "could not extract $archive" }
    }
    $binary = Get-ChildItem -Path $work -Recurse -File -Filter "$tool.exe" | Select-Object -First 1
    if (-not $binary) { throw "$archive holds no $tool.exe" }
    Copy-Item $binary.FullName (Join-Path $binDir "$tool.exe") -Force
    Remove-Item -Recurse -Force $work
    Write-Output "installed $tool $(Get-Field $tool 'version')"
}
