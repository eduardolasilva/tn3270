<#
.SYNOPSIS
  Compila, testa e empacota o emulador TN3270 (Rust) para Windows.

.EXAMPLE
  .\packaging\windows\build.ps1                # x64: testes + release + instalador
  .\packaging\windows\build.ps1 -Arm64         # também ARM64 (requer: rustup target add aarch64-pc-windows-msvc)
  .\packaging\windows\build.ps1 -SkipTests -NoInstaller
#>
param(
    [switch]$Arm64,
    [switch]$SkipTests,
    [switch]$NoInstaller
)
$ErrorActionPreference = 'Stop'
$root = Resolve-Path (Join-Path $PSScriptRoot '..\..')
Set-Location $root

function Step($text) { Write-Host "`n==> $text" -ForegroundColor Cyan }

if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    throw 'cargo não encontrado. Instale o Rust com: winget install Rustlang.Rustup  (e reabra o PowerShell)'
}
$version = (Select-String -Path Cargo.toml -Pattern '^version\s*=\s*"(.+)"').Matches[0].Groups[1].Value
Write-Host "TN3270 $version - $(cargo --version)"

if (-not $SkipTests) {
    Step 'Testes (cargo test --workspace)'
    cargo test --workspace --release
    if ($LASTEXITCODE -ne 0) { throw 'Os testes falharam.' }
}

$targets = @(@{ Triple = 'x86_64-pc-windows-msvc'; Dir = 'x64' })
if ($Arm64) { $targets += @{ Triple = 'aarch64-pc-windows-msvc'; Dir = 'arm64' } }

foreach ($t in $targets) {
    Step "Compilação release $($t.Triple)"
    cargo build --release --target $t.Triple -p tn3270-tui -p tn3270-gui
    if ($LASTEXITCODE -ne 0) { throw "Falha a compilar $($t.Triple)." }
    $out = Join-Path $root "dist\windows\$($t.Dir)"
    New-Item -ItemType Directory -Force -Path $out | Out-Null
    Copy-Item "target\$($t.Triple)\release\tn3270.exe", "target\$($t.Triple)\release\tn3270-gui.exe" $out -Force
    Write-Host "Binários em $out"
}

# Versão portátil (zip) da arquitetura x64
Step 'Versão portátil (zip)'
$zip = Join-Path $root "dist\windows\tn3270-$version-windows-x64.zip"
Compress-Archive -Path "dist\windows\x64\*", 'README.md' -DestinationPath $zip -Force
Write-Host $zip

if ($NoInstaller) { return }

Step 'Instalador (Inno Setup)'
$iscc = Get-ChildItem -Path "${env:ProgramFiles(x86)}\Inno Setup*", "$env:ProgramFiles\Inno Setup*", "$env:LOCALAPPDATA\Programs\Inno Setup*" `
            -Filter ISCC.exe -Recurse -ErrorAction SilentlyContinue | Select-Object -First 1
if (-not $iscc) {
    Write-Warning 'Inno Setup não encontrado (winget install JRSoftware.InnoSetup). Instalador não gerado.'
    return
}
& $iscc.FullName "/DAppVersion=$version" (Join-Path $PSScriptRoot 'installer.iss')
if ($LASTEXITCODE -ne 0) { throw 'O Inno Setup falhou.' }
Write-Host "`nInstalador: dist\windows\TN3270-Setup-$version.exe" -ForegroundColor Green
