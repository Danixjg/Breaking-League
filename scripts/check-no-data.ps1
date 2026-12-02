# Fail if any staged path is GRID data, an extract, a cache or a video.
# Use as a pre-commit hook on Windows: see README in scripts/ or run before each commit.
$ErrorActionPreference = 'Stop'
$pattern = '(^|/)(target|\.cache|node_modules|stl-hackathon-2026-grid-starter)/|^ui/dist/|\.(zst|jsonl|parquet|sqlite|duckdb|mp4|mkv|webm)$'
$bad = git diff --cached --name-only --diff-filter=ACMR | Where-Object { $_ -match $pattern }
if ($bad) {
    Write-Error ("Refusing to commit data, caches or videos (see AGENTS.md):`n  " + ($bad -join "`n  "))
    exit 1
}
