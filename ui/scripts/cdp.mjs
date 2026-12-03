// Dev tool: drive the running app's WebView2 over the DevTools protocol.
// Start the app with remote debugging enabled, e.g. (PowerShell):
//   $env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS="--remote-debugging-port=9222"; ui/node_modules/.bin/tauri dev
// Then:
//   node ui/scripts/cdp.mjs eval "location.hash='#library'; location.reload()"
//   node ui/scripts/cdp.mjs shot target/shots/library.png
// Screenshots go wherever you say; keep them in target/ (ignored): they show Riot art.
import { writeFileSync, mkdirSync } from 'node:fs'
import { dirname } from 'node:path'

const port = process.env.CDP_PORT ?? '9222'
const [cmd, arg] = process.argv.slice(2)

const targets = await (await fetch(`http://127.0.0.1:${port}/json`)).json()
const page = targets.find((t) => t.type === 'page')
if (!page) throw new Error('no page target: is the app running with remote debugging?')

const ws = new WebSocket(page.webSocketDebuggerUrl)
await new Promise((ok, fail) => {
  ws.onopen = ok
  ws.onerror = fail
})
let next = 1
const pending = new Map()
ws.onmessage = (m) => {
  const msg = JSON.parse(m.data)
  if (msg.id && pending.has(msg.id)) {
    pending.get(msg.id)(msg)
    pending.delete(msg.id)
  }
}
const send = (method, params = {}) =>
  new Promise((ok) => {
    const id = next++
    pending.set(id, ok)
    ws.send(JSON.stringify({ id, method, params }))
  })

if (cmd === 'eval') {
  const r = await send('Runtime.evaluate', { expression: arg, awaitPromise: true, returnByValue: true })
  console.log(JSON.stringify(r.result?.result?.value ?? r.result ?? r.error))
} else if (cmd === 'shot') {
  const r = await send('Page.captureScreenshot', { format: 'png' })
  mkdirSync(dirname(arg), { recursive: true })
  writeFileSync(arg, Buffer.from(r.result.data, 'base64'))
  console.log(`saved ${arg}`)
} else {
  console.log('usage: cdp.mjs eval <js> | shot <file.png>')
}
ws.close()
