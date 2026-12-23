$ErrorActionPreference = 'Stop'
Set-Location (Join-Path $PSScriptRoot '..')
$root = (Get-Location).Path
$release = & (Join-Path $PSScriptRoot 'get-version.ps1')
$sdk = Join-Path ${env:ProgramFiles(x86)} 'Windows Kits\10\bin'
$rc = Get-ChildItem $sdk -Directory | Where-Object { $_.Name -match '^\d+\.\d+\.\d+\.\d+$' } |
    Sort-Object { [version]$_.Name } -Descending |
    ForEach-Object { Join-Path $_.FullName 'x64\rc.exe' } |
    Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $rc) { throw 'Windows SDK resource compiler not found.' }
New-Item -ItemType Directory -Force target | Out-Null
$res = Join-Path $root 'target\combo-assist.res'
$generatedResource = Join-Path $root 'target\version.rc'
$template = Get-Content -Raw (Join-Path $PSScriptRoot 'version.rc')
$resource = $template.Replace('@NUMERIC_VERSION@', $release.NumericVersion).Replace('@FILE_FLAGS@', $release.FileFlags).Replace('@SEMVER@', $release.Version)
Set-Content -Path $generatedResource -Value $resource -Encoding ascii
& $rc /nologo /fo $res $generatedResource
if ($LASTEXITCODE -ne 0) { throw 'Resource compilation failed.' }
cargo rustc --release --locked --target x86_64-pc-windows-msvc --bin witcher1-combo-assist -- -C "link-arg=$res"
if ($LASTEXITCODE -ne 0) { throw 'Release build failed.' }
$exe = Join-Path $root 'target\x86_64-pc-windows-msvc\release\witcher1-combo-assist.exe'
$v = (Get-Item $exe).VersionInfo
$fixedVersion = @($v.FileMajorPart, $v.FileMinorPart, $v.FileBuildPart, $v.FilePrivatePart) -join ','
if ($v.ProductVersion -ne $release.Version -or $v.FileVersion -ne $release.Version -or
    $v.ProductName -ne 'Witcher 1 Combo Assist' -or $fixedVersion -ne $release.NumericVersion -or
    $v.IsPreRelease -ne $release.Prerelease) {
    throw 'Expected executable version metadata missing.'
}
