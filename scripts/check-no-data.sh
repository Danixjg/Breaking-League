#!/usr/bin/env bash
# Fail if any staged path is GRID data, an extract, a cache or a video.
# Use as a pre-commit hook:  ln -s ../../scripts/check-no-data.sh .git/hooks/pre-commit
set -euo pipefail
pattern='(^|/)(target|\.cache|node_modules|stl-hackathon-2026-grid-starter)/|^ui/dist/|\.(zst|jsonl|parquet|sqlite|duckdb|mp4|mkv|webm)$'
bad=$(git diff --cached --name-only --diff-filter=ACMR | grep -E "$pattern" || true)
if [ -n "$bad" ]; then
  echo "Refusing to commit data, caches or videos (see AGENTS.md):" >&2
  echo "$bad" | sed 's/^/  /' >&2
  exit 1
fi
