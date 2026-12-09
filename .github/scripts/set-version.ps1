<#
.SYNOPSIS
  Define a versão do app em nsh.json, Cargo.toml e Cargo.lock.
.EXAMPLE
  ./.github/scripts/set-version.ps1 -Version 1.0.0
#>
param(
    [Parameter(Mandatory)]
    # Mantido o formato numérico (1.2.3 ou 1.2.3-1): é o que o instalador aceita como versão do Windows.
    [ValidatePattern('^\d+\.\d+\.\d+(-\d+)?$')]
    [string]$Version
)

$ErrorActionPreference = 'Stop'
$root = Resolve-Path (Join-Path $PSScriptRoot '../..')
$utf8 = New-Object System.Text.UTF8Encoding $false

function Update-First([string]$Path, [string]$Pattern, [string]$Replacement) {
    $file = Join-Path $root $Path
    $text = [IO.File]::ReadAllText($file)
    $regex = [regex]::new($Pattern, 'Multiline')
    if (-not $regex.IsMatch($text)) { throw "Versão não encontrada em $Path" }
    [IO.File]::WriteAllText($file, $regex.Replace($text, $Replacement, 1), $utf8)
    Write-Host "  $Path -> $Version"
}

Write-Host "Definindo versão $Version"
# Chave "version" do nsh.json (metadados do pacote e do instalador).
Update-First 'nsh.json' '"version"\s*:\s*"[^"]*"' "`"version`": `"$Version`""
# Primeira linha version = "..." do Cargo.toml (seção [package]).
Update-First 'Cargo.toml' '^version\s*=\s*"[^"]*"' "version = `"$Version`""
# Entrada do próprio pacote no Cargo.lock.
Update-First 'Cargo.lock' '(?<=name = "save-before-death"\r?\nversion = ")[^"]*(?=")' $Version
# O núcleo e o CLI acompanham a versão do app (`sbdeath --version`).
foreach ($crate in 'sbd-core', 'sbdeath') {
    Update-First "crates/$crate/Cargo.toml" '^version\s*=\s*"[^"]*"' "version = `"$Version`""
    Update-First 'Cargo.lock' "(?<=name = `"$crate`"\r?\nversion = `")[^`"]*(?=`")" $Version
}
