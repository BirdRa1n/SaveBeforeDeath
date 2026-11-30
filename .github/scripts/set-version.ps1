<#
.SYNOPSIS
  Define a versão do app em tauri.conf.json, Cargo.toml e Cargo.lock.
.EXAMPLE
  ./.github/scripts/set-version.ps1 -Version 0.2.0
#>
param(
    [Parameter(Mandatory)]
    # O instalador .msi (WiX) só aceita pré-release numérico: 1.2.3 ou 1.2.3-1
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
# Primeira chave "version" do tauri.conf.json (raiz do arquivo).
Update-First 'src-tauri/tauri.conf.json' '"version"\s*:\s*"[^"]*"' "`"version`": `"$Version`""
# Primeira linha version = "..." do Cargo.toml (seção [package]).
Update-First 'src-tauri/Cargo.toml' '^version\s*=\s*"[^"]*"' "version = `"$Version`""
# Entrada do próprio pacote no Cargo.lock.
Update-First 'src-tauri/Cargo.lock' '(?<=name = "save-before-death"\r?\nversion = ")[^"]*(?=")' $Version
