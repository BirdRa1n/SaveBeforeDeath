<#
.SYNOPSIS
  Gera o instalador do Windows com o nsh e junta os arquivos da release em dist/.
.DESCRIPTION
  Usado pelo CI (ci.yml) e pela release (release.yml). Precisa do `nsh` no PATH e do
  Inno Setup 6 instalado (o `nsh package` gera o script .iss; o ISCC compila o setup).
.EXAMPLE
  ./.github/scripts/package.ps1 -Version 1.0.0
#>
param(
    [Parameter(Mandatory)]
    [string]$Version,
    [string]$Out = 'dist'
)

$ErrorActionPreference = 'Stop'
$root = Resolve-Path (Join-Path $PSScriptRoot '../..')
Set-Location $root

$name = 'SaveBeforeDeath'
$pkg = Join-Path $root '.nsh/out'

nsh package --target windows --icon assets/icon.png --app-version $Version
if ($LASTEXITCODE -ne 0) { throw "nsh package falhou" }

# O nsh compila o setup sozinho quando acha o Inno Setup; se não achou, compila o .iss aqui.
$setup = Join-Path $pkg "$name-setup.exe"
if (-not (Test-Path $setup)) {
    $iss = Join-Path $pkg "$name.iss"
    if (-not (Test-Path $iss)) { throw "nsh package não gerou $name.iss" }
    $iscc = @(
        (Get-Command ISCC.exe -ErrorAction SilentlyContinue).Source,
        "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe",
        "$env:ProgramFiles\Inno Setup 6\ISCC.exe",
        "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe"
    ) | Where-Object { $_ -and (Test-Path $_) } | Select-Object -First 1
    if (-not $iscc) { throw "Inno Setup 6 (ISCC.exe) não encontrado" }
    & $iscc /Q $iss
    if ($LASTEXITCODE -ne 0) { throw "ISCC falhou" }
    if (-not (Test-Path $setup)) { $setup = Get-ChildItem $pkg -Filter '*setup*.exe' -Recurse | Select-Object -First 1 -ExpandProperty FullName }
    if (-not $setup) { throw "Instalador não encontrado depois do ISCC" }
}

$dist = New-Item -ItemType Directory -Force $Out
Copy-Item $setup (Join-Path $dist "$name-$Version-setup.exe")
Copy-Item (Join-Path $pkg "$name.zip") (Join-Path $dist "$name-$Version-portable.zip")

$files = Get-ChildItem $dist -File | Where-Object Name -ne 'SHA256SUMS.txt'
$files | ForEach-Object {
    "{0}  {1}" -f (Get-FileHash $_.FullName -Algorithm SHA256).Hash.ToLower(), $_.Name
} | Set-Content (Join-Path $dist 'SHA256SUMS.txt') -Encoding utf8
Get-ChildItem $dist | Format-Table Name, Length
