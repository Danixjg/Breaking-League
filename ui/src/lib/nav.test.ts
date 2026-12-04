import { describe, expect, it } from 'vitest'
import { createNav, SCREENS, screenFromHash } from './nav.svelte'

describe('nav', () => {
  it('starts on the draft screen and lists every screen once', () => {
    const nav = createNav()
    expect(nav.current.screen).toBe('draft')
    expect(new Set(SCREENS.map((s) => s.id)).size).toBe(SCREENS.length)
    expect(SCREENS.map((s) => s.id)).toEqual(['draft', 'builds', 'scout', 'review', 'lessons', 'library', 'settings'])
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
