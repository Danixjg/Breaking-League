#!/usr/bin/env bash
# The definition of "green" (AGENTS.md): run before merging. .github/workflows/ci.yml mirrors it (manual runs only).
#   scripts/check.sh              # everything except the installer
#   scripts/check.sh --installer  # also build the Windows installer (tauri build --bundles nsis)
#   scripts/check.sh --e2e        # also run the end-to-end tests (smoke + video lesson); needs
#                                 # tauri-driver and msedgedriver on PATH, ffmpeg for the lesson
# Keep this list in step with ci.yml and scripts/check.ps1.
set -euo pipefail
cd "$(dirname "$0")/.."

installer=false
e2e=false
for arg in "$@"; do
  case "$arg" in
    --installer) installer=true ;;
    --e2e) e2e=true ;;
    *) echo "unknown argument: $arg" >&2; exit 2 ;;
  esac
done

step() { printf '\n==> %s\n' "$*"; "$@"; }

# No licensed data in git (tracked files and the index).
bad=$(git ls-files | grep -E '(^|/)(target|\.cache|node_modules|stl-hackathon-2026-grid-starter)/|^ui/dist/|\.(zst|jsonl|parquet|sqlite|duckdb|mp4|mkv|webm)$' || true)
if [ -n "$bad" ]; then echo "Licensed data, caches or videos are tracked:"; echo "$bad"; exit 1; fi
step scripts/check-no-data.sh

# Frontend: tauri::generate_context! embeds ui/dist, so build it before any cargo step.
step npm --prefix ui ci
step npm --prefix ui run build
step npm --prefix ui run check
step npm --prefix ui test

# Rust.
step cargo fmt --all --check
step cargo clippy --workspace --all-targets -- -D warnings
step cargo clippy --workspace --all-targets --all-features -- -D warnings
step cargo test --workspace
step cargo test -p core-model --features specta

if $e2e; then
  # One debug build (dev screens on, frontend embedded), shared by both suites.
  step ui/node_modules/.bin/tauri build --debug --no-bundle
  E2E_SKIP_BUILD=1 step npm --prefix ui run test:smoke
  E2E_SKIP_BUILD=1 step npm --prefix ui run test:e2e
fi
if $installer; then
  step ui/node_modules/.bin/tauri build --bundles nsis
fi
printf '\nGreen: all checks passed.\n'
