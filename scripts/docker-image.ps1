# A szerver konténer-image-ének építése és mentése .tar fájlba, a Synology
# Container Manager "Image > Hozzáadás > Hozzáadás fájlból" funkciójához.
#
#   .\scripts\docker-image.ps1               x86-64 NAS (Intel / AMD processzor)
#   .\scripts\docker-image.ps1 -Arch arm64   ARM NAS (pl. Realtek RTD1296 / RTD1619)
#
# Előfeltétel: futó Docker Desktop. Az arm64 építés x86-os gépen emulációval fut,
# ez 10-20 percig is eltarthat.

param(
    [ValidateSet("amd64", "arm64")]
    [string]$Arch = "amd64"
)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
$version = (Select-String -Path "$root\server\Cargo.toml" -Pattern '^version = "(.+)"').Matches[0].Groups[1].Value
$dist = Join-Path $root "dist"
New-Item -ItemType Directory -Force $dist | Out-Null
$out = Join-Path $dist "weatherstation-server_${version}_docker-$Arch.tar"

Write-Host "Építés: weatherstation-server $version ($Arch) -> $out"
# A docker a folyamatjelzést a stderr-re írja; a Windows PowerShell 5.1 ezt
# "Stop" mellett hibának venné, ezért itt csak a kilépési kódot figyeljük.
$ErrorActionPreference = "Continue"
docker buildx build `
    --platform "linux/$Arch" `
    --build-arg "VERSION=$version" `
    --tag "weatherstation-server:latest" `
    --tag "weatherstation-server:$version" `
    --output "type=docker,dest=$out" `
    "$root\server"
if ($LASTEXITCODE -ne 0) { throw "a docker buildx build sikertelen" }

Write-Host "Kész: $out"
Write-Host "Container Manager: Image > Hozzáadás > Hozzáadás fájlból, majd a projekt újraépítése."
