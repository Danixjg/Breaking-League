// WebdriverIO config for the video lesson e2e test. Run through run.mjs, which
// generates the clip and builds the app first.
import { spawn } from 'node:child_process'
import path from 'node:path'
import { fileURLToPath } from 'node:url'

const here = path.dirname(fileURLToPath(import.meta.url))
const root = path.resolve(here, '..', '..', '..')
const exe = path.join(root, 'target', 'debug', process.platform === 'win32' ? 'breaking-league.exe' : 'breaking-league')

let driver

export const config = {
  runner: 'local',
  specs: [path.join(here, 'lesson.e2e.mjs')],
  maxInstances: 1,
  hostname: '127.0.0.1',
  port: 4444,
  capabilities: [
    {
      maxInstances: 1,
      'tauri:options': { application: exe },
      // tauri-driver speaks classic WebDriver only.
      'wdio:enforceWebDriverClassic': true,
    },
  ],
  framework: 'mocha',
  reporters: ['spec'],
  mochaOpts: { ui: 'bdd', timeout: 90_000 },
  logLevel: 'warn',
  waitforTimeout: 20_000,
  beforeSession() {
    // The app inherits this process's env, including BREAKING_LEAGUE_E2E_VIDEO.
    driver = spawn('tauri-driver', [], { stdio: [null, process.stdout, process.stderr], shell: process.platform === 'win32' })
  },
  afterSession() {
    driver?.kill()
  },
}
