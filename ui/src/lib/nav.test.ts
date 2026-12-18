import { describe, expect, it } from 'vitest'
import { createNav, isDevBuild, SCREENS, screenFromHash, visibleScreens } from './nav.svelte'

describe('nav', () => {
  it('starts on the draft screen and lists every screen once', () => {
    const nav = createNav()
    expect(nav.current.screen).toBe('draft')
    expect(new Set(SCREENS.map((s) => s.id)).size).toBe(SCREENS.length)
    expect(SCREENS.map((s) => s.id)).toEqual(['draft', 'builds', 'scout', 'review', 'lessons', 'puzzles', 'library', 'settings'])
  })
  it('carries parameters, e.g. library → builds for a champion', () => {
    const nav = createNav()
    nav.go('builds', { champion: 'KSante' })
    expect(nav.current).toEqual({ screen: 'builds', params: { champion: 'KSante' } })
    nav.go('library')
    expect(nav.current.params).toEqual({})
  })
})


describe('screenFromHash', () => {
  it('opens the screen named in the URL hash, else draft', () => {
    expect(screenFromHash('#library')).toBe('library')
    expect(screenFromHash('#nope')).toBe('draft')
    expect(screenFromHash('')).toBe('draft')
  })
})

describe('dev-only screens', () => {
  it('accepts #/name as well as #name', () => {
    expect(screenFromHash('#/library')).toBe('library')
  })
  it('opens the video lab only in development builds', () => {
    expect(screenFromHash('#/video-lab', true)).toBe('video-lab')
    expect(screenFromHash('#video-lab', true)).toBe('video-lab')
    expect(screenFromHash('#/video-lab', false)).toBe('draft')
    expect(screenFromHash('#/video-lab')).toBe('draft')
  })
  it('lists the video lab tab only in development builds', () => {
    expect(visibleScreens(false)).toEqual(SCREENS)
    expect(visibleScreens(true).map((s) => s.id)).toEqual([...SCREENS.map((s) => s.id), 'video-lab'])
  })
  it('dev screens show in vite dev and in debug app builds (the end-to-end tests), not in release', () => {
    expect(isDevBuild({ DEV: true })).toBe(true)
    expect(isDevBuild({ DEV: false, TAURI_ENV_DEBUG: 'true' })).toBe(true)
    expect(isDevBuild({ DEV: false, TAURI_ENV_DEBUG: 'false' })).toBe(false)
    expect(isDevBuild({ DEV: false })).toBe(false)
  })
})
