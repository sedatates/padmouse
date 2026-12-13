# PadMouse derleme betiği: exe + simge + kurulum dosyası -> dist\
param([string]$Version = "1.0.0")
# Not: cargo bilgileri stderr'e yazar; hatalar $LASTEXITCODE ile yakalanır.
$ErrorActionPreference = "Continue"
$root = $PSScriptRoot
$cargo = (Get-Command cargo -ErrorAction SilentlyContinue).Source
if (-not $cargo) { $cargo = "$env:USERPROFILE\.cargo\bin\cargo.exe" }
$target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $root "target" }

& $cargo build --release --manifest-path "$root\Cargo.toml" 2>&1 | Out-Host
if ($LASTEXITCODE) { throw "cargo build başarısız" }

New-Item -ItemType Directory -Force "$root\dist", "$root\assets" | Out-Null
Copy-Item "$target\release\padmouse.exe" "$root\dist\PadMouse.exe" -Force
Start-Process "$root\dist\PadMouse.exe" -ArgumentList "--ikon-yaz", "$root\assets\padmouse.ico" -Wait

$iscc = @("$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe", "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe") |
    Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $iscc) { throw "Inno Setup 6 bulunamadı: winget install JRSoftware.InnoSetup" }
& $iscc /Q "/DAppVersion=$Version" "$root\installer\padmouse.iss"
if ($LASTEXITCODE) { throw "Inno Setup derlemesi başarısız" }

Get-ChildItem "$root\dist" | ForEach-Object { "{0,-32} {1,10:N0} bayt  SHA256 {2}" -f $_.Name, $_.Length, (Get-FileHash $_.FullName).Hash }

