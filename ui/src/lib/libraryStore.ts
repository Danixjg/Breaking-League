// The library (champions + items) is static per session: load it once.
import { commands, type Library } from './bindings'

let cached: Promise<Library> | null = null

export function loadLibrary(): Promise<Library> {
  cached ??= commands.library().catch((e) => {
    cached = null
    throw e
  })
  return cached
}
