// Smoke test (Windows, tauri-driver + WebdriverIO): opens every screen.
//
//   npm --prefix ui run test:smoke
//
// Builds the app in debug mode with the frontend embedded (set E2E_SKIP_BUILD=1
// to reuse the last build), then runs wdio.conf.mjs. Needs
// `cargo install tauri-driver --locked` and msedgedriver matching the installed
// WebView2 on PATH. Works without GRID data or trained models: the screens say
// how to set them up instead.
import { spawnSync } from 'node:child_process'
import path from 'node:path'
import { fileURLToPath } from 'node:url'

const here = path.dirname(fileURLToPath(import.meta.url))
const ui = path.resolve(here, '..', '..')
const run = (cmd, args, opts = {}) => spawnSync(cmd, args, { stdio: 'inherit', shell: process.platform === 'win32', ...opts })
const has = (cmd) => spawnSync(cmd, ['--version'], { stdio: 'ignore', shell: process.platform === 'win32' }).status === 0

if (!has('tauri-driver')) {
  console.error('tauri-driver not found: cargo install tauri-driver --locked')
  process.exit(1)
}
if (!process.env.E2E_SKIP_BUILD) {
  const b = run('npx', ['tauri', 'build', '--debug', '--no-bundle'], { cwd: ui })
  if (b.status !== 0) process.exit(b.status ?? 1)
}
const wdio = run('npx', ['wdio', 'run', path.join(here, 'wdio.conf.mjs')], { cwd: ui })
process.exit(wdio.status ?? 1)
