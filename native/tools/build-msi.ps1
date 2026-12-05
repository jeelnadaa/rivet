<#
.SYNOPSIS
  Build rivet.exe (release) and the per-user MSI, and optionally the signed update manifest.

.EXAMPLE
  ./tools/build-msi.ps1 -Version 0.2.0
  ./tools/build-msi.ps1 -Version 0.2.0 -Manifest -Notes notes.md

  -Manifest signs latest.json with the key in RIVET_SIGNING_KEY (CI secret) or
  %USERPROFILE%\.rivet\update-signing.key. Run from anywhere; paths are relative to native/.
#>
param(
  [Parameter(Mandatory = $true)][string]$Version,
  [switch]$Manifest,
  [string]$Notes = "",
  [string]$OutDir = "dist",
  [switch]$SkipBuild
)
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot   # native/
Set-Location $root

$v = $Version.TrimStart("v")
if ($v -notmatch '^\d+\.\d+\.\d+(-[0-9A-Za-z.]+)?$') { throw "Version must look like 1.2.3 or 1.2.3-beta.1" }
# MSI versions are numeric only: drop any pre-release suffix for the package version.
$msiVersion = ($v -split '-')[0]

# Stamp the version into the workspace so the exe's version resource and updater agree.
$cargo = Get-Content Cargo.toml -Raw
$cargo = [regex]::Replace($cargo, '(?m)^(\[workspace\.package\][\s\S]*?^version\s*=\s*")[^"]*(")', "`${1}$v`${2}")
Set-Content Cargo.toml $cargo -NoNewline

if (-not $SkipBuild) {
  cargo build --release -p rivet -p rivet-update --bins
  if ($LASTEXITCODE -ne 0) { throw "cargo build failed" }
}

New-Item -ItemType Directory -Force $OutDir | Out-Null
$msi = Join-Path $OutDir "Rivet-$v-x64.msi"
dotnet tool restore | Out-Null
dotnet tool run wix build installer/Rivet.wxs -arch x64 -d "Version=$msiVersion" -d "BinDir=target/release" -o $msi
if ($LASTEXITCODE -ne 0) { throw "wix build failed" }
Remove-Item (Join-Path $OutDir "*.wixpdb") -ErrorAction SilentlyContinue
Write-Host "MSI: $msi"

if ($Manifest) {
  $margs = @("manifest", "--msi", $msi, "--version", $v, "--out", (Join-Path $OutDir "latest.json"))
  if ($Notes) { $margs += @("--notes", $Notes) }
  & ./target/release/rivet-release.exe @margs
  if ($LASTEXITCODE -ne 0) { throw "manifest signing failed" }
  & ./target/release/rivet-release.exe verify (Join-Path $OutDir "latest.json") --msi $msi
  if ($LASTEXITCODE -ne 0) { throw "manifest verification failed" }
}
