# Read the root application version through Cargo, not a second version file.
$ErrorActionPreference = 'Stop'
$manifest = Join-Path (Join-Path $PSScriptRoot '..') 'Cargo.toml'
$json = cargo metadata --format-version 1 --no-deps --locked --manifest-path $manifest
if ($LASTEXITCODE -ne 0) { throw 'Cargo metadata failed. Check Cargo.toml and Cargo.lock.' }
$metadata = ($json -join "`n") | ConvertFrom-Json
$packages = @($metadata.packages | Where-Object { $_.name -eq 'witcher1-combo-assist' })
if ($packages.Count -ne 1) { throw 'Expected exactly one application package.' }
$version = [string]$packages[0].version

# Support stable X.Y.Z and numbered alpha/beta/rc releases. The fixed Windows
# resource fields are unsigned 16-bit integers; reject unsupported versions.
$pattern = '^(?<major>0|[1-9][0-9]*)\.(?<minor>0|[1-9][0-9]*)\.(?<patch>0|[1-9][0-9]*)(?:-(?<channel>alpha|beta|rc)\.(?<serial>[1-9][0-9]*))?$'
$match = [regex]::Match($version, $pattern)
if (-not $match.Success) { throw "Unsupported release version: $version" }
$isPrerelease = $match.Groups['channel'].Success
$serial = if ($isPrerelease) { $match.Groups['serial'].Value } else { '0' }
$parts = @($match.Groups['major'].Value, $match.Groups['minor'].Value, $match.Groups['patch'].Value, $serial)
foreach ($part in $parts) {
    $word = [uint16]0
    if (-not [uint16]::TryParse($part, [ref]$word)) {
        throw "Version component exceeds Windows VERSIONINFO range: $part"
    }
}

[pscustomobject]@{
    Version = $version
    NumericVersion = ($parts -join ',')
    Prerelease = $isPrerelease
    FileFlags = if ($isPrerelease) { '0x2L' } else { '0x0L' }
}
