$ErrorActionPreference = "Stop"

$repoRoot = Split-Path -Parent $PSScriptRoot
Set-Location $repoRoot

# Read version dynamically from Cargo.toml
$cargoToml = Get-Content "$repoRoot\Cargo.toml" -Raw
if ($cargoToml -match '(?m)^version\s*=\s*"([^"]+)"') {
    $version = $Matches[1]
} else {
    throw "Could not parse version from Cargo.toml"
}

$exeSource = "$repoRoot\target\release\dns-benchmark.exe"
if (-not (Test-Path $exeSource)) {
    throw "Release binary not found at $exeSource. Run cargo build --release --offline first."
}

$stageName = "DNS-Benchmark-v$version-win64"
$stageDir = "$repoRoot\dist\$stageName"
$zipPath = "$repoRoot\dist\$stageName.zip"

if (Test-Path $stageDir) { Remove-Item -Recurse -Force $stageDir }
if (Test-Path $zipPath) { Remove-Item -Force $zipPath }

New-Item -ItemType Directory -Force -Path "$stageDir\locales" | Out-Null

# Stage clean release payload:
# en-US is built into the executable; locales/ holds only extra translations.
Copy-Item $exeSource "$stageDir\dns-benchmark.exe"
Copy-Item "$repoRoot\locales\zh-TW.json" "$stageDir\locales\zh-TW.json"
Copy-Item "$repoRoot\README.md" "$stageDir\README.md"

# Verify embedded PE icon via Windows API
Add-Type -AssemblyName System.Drawing
$icon = [System.Drawing.Icon]::ExtractAssociatedIcon("$stageDir\dns-benchmark.exe")
if ($null -eq $icon -or $icon.Width -le 0) {
    throw "Failed to extract embedded icon from dns-benchmark.exe"
}
Write-Host "Verified embedded EXE icon: $($icon.Width)x$($icon.Height)"
$icon.Dispose()

# Create release zip
Compress-Archive -Path "$stageDir\*" -DestinationPath $zipPath -CompressionLevel Optimal
$hash = (Get-FileHash -Path $zipPath -Algorithm SHA256).Hash
$sizeMB = [Math]::Round((Get-Item $zipPath).Length / 1MB, 2)

Write-Host "Staged clean folder: $stageDir"
Get-ChildItem -Recurse $stageDir | Select-Object FullName, Length | Format-Table -AutoSize
Write-Host "Release archive: $zipPath ($sizeMB MB)"
Write-Host "SHA256: $hash"
