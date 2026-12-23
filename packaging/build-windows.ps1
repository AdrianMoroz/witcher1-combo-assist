$ErrorActionPreference = 'Stop'
Set-Location (Join-Path $PSScriptRoot '..')
$root = (Get-Location).Path
$sdk = Join-Path ${env:ProgramFiles(x86)} 'Windows Kits\10\bin'
$rc = Get-ChildItem $sdk -Directory | Where-Object { $_.Name -match '^\d+\.\d+\.\d+\.\d+$' } |
    Sort-Object { [version]$_.Name } -Descending |
    ForEach-Object { Join-Path $_.FullName 'x64\rc.exe' } |
    Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $rc) { throw 'Windows SDK resource compiler not found.' }
New-Item -ItemType Directory -Force target | Out-Null
$res = Join-Path $root 'target\combo-assist.res'
& $rc /nologo /fo $res (Join-Path $root 'packaging\version.rc')
if ($LASTEXITCODE -ne 0) { throw 'Resource compilation failed.' }
cargo rustc --release --locked --target x86_64-pc-windows-msvc --bin witcher1-combo-assist -- -C "link-arg=$res"
if ($LASTEXITCODE -ne 0) { throw 'Release build failed.' }
$exe = Join-Path $root 'target\x86_64-pc-windows-msvc\release\witcher1-combo-assist.exe'
$v = (Get-Item $exe).VersionInfo
if ($v.ProductVersion -ne '0.1.0-alpha.2' -or $v.ProductName -ne 'Witcher 1 Combo Assist') {
    throw 'Expected executable version metadata missing.'
}
