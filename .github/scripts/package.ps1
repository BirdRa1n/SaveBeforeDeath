<#
.SYNOPSIS
  Gera o instalador do Windows com o nsh e junta os arquivos da release em dist/.
.DESCRIPTION
  Usado pelo CI (ci.yml) e pela release (release.yml). Precisa do `nsh` no PATH e do
  Inno Setup 6 instalado (o `nsh package` gera o script .iss; o ISCC compila o setup).

  O CLI `sbdeath` vai junto: o executável entra na pasta do app (e assim no setup e
  no .zip portátil) e o setup coloca essa pasta no PATH do usuário (sbdeath.iss).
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

# Junta as seções de $Extra no .iss: as entradas de uma seção que já existe (ex.: [Run])
# entram logo depois do cabeçalho dela; as outras seções vão para o fim.
function Merge-Iss([string]$Iss, [string]$Extra) {
    $lines = [Collections.Generic.List[string]]([IO.File]::ReadAllLines($Iss))
    $sections = [ordered]@{}
    $current = $null
    foreach ($l in [IO.File]::ReadAllLines($Extra)) {
        if ($l -match '^\[(.+)\]\s*$') { $current = $Matches[0].Trim(); $sections[$current] = @(); continue }
        if ($current -and $l.Trim() -and -not $l.TrimStart().StartsWith(';')) { $sections[$current] += $l }
    }
    foreach ($header in $sections.Keys) {
        $at = $lines.FindIndex({ param($x) $x.Trim() -eq $header })
        if ($at -ge 0) {
            $lines.InsertRange($at + 1, [string[]]$sections[$header])
        } else {
            $lines.Add(''); $lines.Add($header); $lines.AddRange([string[]]$sections[$header])
        }
    }
    [IO.File]::WriteAllLines($Iss, $lines, (New-Object System.Text.UTF8Encoding $true))
}

$name = 'SaveBeforeDeath'
$pkg = Join-Path $root '.nsh/out'

# CLI sbdeath (crates/sbdeath): compilado antes, para entrar na pasta do app.
cargo build --release --locked -p sbdeath
if ($LASTEXITCODE -ne 0) { throw "build do sbdeath falhou" }
$cli = Join-Path $root 'target/release/sbdeath.exe'

nsh package --target windows --icon assets/icon.png --app-version $Version
if ($LASTEXITCODE -ne 0) { throw "nsh package falhou" }

# O sbdeath vai na pasta do app, ao lado do SaveBeforeDeath.exe (o `sbdeath gui` e o
# `config set autostart` procuram o app ali). O .zip portátil é refeito com ele.
$appDir = Join-Path $pkg $name
Copy-Item $cli $appDir -Force
Remove-Item (Join-Path $pkg "$name.zip") -Force
Compress-Archive -Path $appDir -DestinationPath (Join-Path $pkg "$name.zip")

# O setup que o nsh compila sozinho (quando acha o Inno Setup) não tem o sbdeath nem
# o PATH: descarta e compila de novo o .iss com o sbdeath.iss no fim.
$setup = Join-Path $pkg "$name-setup.exe"
Remove-Item $setup -Force -ErrorAction SilentlyContinue
$iss = Join-Path $pkg "$name.iss"
if (-not (Test-Path $iss)) { throw "nsh package não gerou $name.iss" }
Merge-Iss $iss (Join-Path $PSScriptRoot 'sbdeath.iss')
$iscc = @(
    (Get-Command ISCC.exe -ErrorAction SilentlyContinue).Source,
    "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe",
    "$env:ProgramFiles\Inno Setup 6\ISCC.exe",
    "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe"
) | Where-Object { $_ -and (Test-Path $_) } | Select-Object -First 1
if (-not $iscc) { throw "Inno Setup 6 (ISCC.exe) não encontrado" }
& $iscc /Q "/O$pkg" $iss
if ($LASTEXITCODE -ne 0) { throw "ISCC falhou" }
if (-not (Test-Path $setup)) { $setup = Get-ChildItem $pkg -Filter '*setup*.exe' -Recurse | Select-Object -First 1 -ExpandProperty FullName }
if (-not $setup) { throw "Instalador não encontrado depois do ISCC" }

$dist = New-Item -ItemType Directory -Force $Out
Copy-Item $setup (Join-Path $dist "$name-$Version-setup.exe")
Copy-Item (Join-Path $pkg "$name.zip") (Join-Path $dist "$name-$Version-portable.zip")

$files = Get-ChildItem $dist -File | Where-Object Name -ne 'SHA256SUMS.txt'
$files | ForEach-Object {
    "{0}  {1}" -f (Get-FileHash $_.FullName -Algorithm SHA256).Hash.ToLower(), $_.Name
} | Set-Content (Join-Path $dist 'SHA256SUMS.txt') -Encoding utf8
Get-ChildItem $dist | Format-Table Name, Length
