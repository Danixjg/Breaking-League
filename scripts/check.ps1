# The definition of "green" (AGENTS.md): run before merging. .github/workflows/ci.yml mirrors it (manual runs only).
#   scripts/check.ps1              # everything except the installer
#   scripts/check.ps1 -Installer   # also build the Windows installer (tauri build --bundles nsis)
# Keep this list in step with ci.yml and scripts/check.sh.
param([switch]$Installer)
$ErrorActionPreference = 'Stop'
Set-Location (Join-Path $PSScriptRoot '..')

function Invoke-Step {
    param([string]$Exe, [string[]]$Arguments)
    Write-Host "`n==> $Exe $($Arguments -join ' ')"
    & $Exe @Arguments
    if ($LASTEXITCODE -ne 0) { throw "failed ($LASTEXITCODE): $Exe $($Arguments -join ' ')" }
}

# No licensed data in git (tracked files and the index).
$pattern = '(^|/)(target|\.cache|node_modules|stl-hackathon-2026-grid-starter)/|^ui/dist/|\.(zst|jsonl|parquet|sqlite|duckdb|mp4|mkv|webm)$'
$bad = git ls-files | Where-Object { $_ -match $pattern }
if ($bad) { throw ("Licensed data, caches or videos are tracked:`n  " + ($bad -join "`n  ")) }
Invoke-Step powershell @('-NoProfile', '-File', 'scripts/check-no-data.ps1')

# Frontend: tauri::generate_context! embeds ui/dist, so build it before any cargo step.
Invoke-Step npm @('--prefix', 'ui', 'ci')
Invoke-Step npm @('--prefix', 'ui', 'run', 'build')
Invoke-Step npm @('--prefix', 'ui', 'run', 'check')
Invoke-Step npm @('--prefix', 'ui', 'test')

# Rust.
Invoke-Step cargo @('fmt', '--all', '--check')
Invoke-Step cargo @('clippy', '--workspace', '--all-targets', '--', '-D', 'warnings')
Invoke-Step cargo @('clippy', '--workspace', '--all-targets', '--all-features', '--', '-D', 'warnings')
Invoke-Step cargo @('test', '--workspace')
Invoke-Step cargo @('test', '-p', 'core-model', '--features', 'specta')

if ($Installer) {
    Invoke-Step 'ui/node_modules/.bin/tauri.cmd' @('build', '--bundles', 'nsis')
}
Write-Host "`nGreen: all checks passed."
