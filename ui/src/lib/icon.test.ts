import { describe, expect, it } from 'vitest'
import { ariaLabel, frameWidth, iconStyle, initials, resolveIcon, useSquare, type IconLookup } from './icon'

const sprite = { sheet: 'champion0.png', x: 96, y: 48, w: 48, h: 48 }
const sheet = { url: 'asset://champion0.png', width: 480, height: 144 }

describe('initials', () => {
  it('takes the first letter of each of the first two words', () => {
    expect(initials('Miss Fortune')).toBe('MF')
    expect(initials('Dr. Mundo')).toBe('DM')
    expect(initials('Nunu & Willump')).toBe('NW')
  })
  it("splits on apostrophes like Kai'Sa", () => {
    expect(initials("Kai'Sa")).toBe('KS')
  })
  it('uses two letters of a single word', () => {
    expect(initials('Ahri')).toBe('Ah')
    expect(initials('Thornmail')).toBe('Th')
  })
  it('never returns an empty string', () => {
    expect(initials('')).toBe('?')
    expect(initials('  ')).toBe('?')
  })
})

describe('frameWidth', () => {
  it('rings champions with 2 px and frames items with 1 px', () => {
    expect(frameWidth('champion')).toBe(2)
    expect(frameWidth('item')).toBe(1)
  })
})

describe('iconStyle', () => {
  it('maps a 48 px icon 1:1 when the inner box is 48 px', () => {
    // size 52 with a 2 px ring → 48 px inner box → scale 1.
    const s = iconStyle(sprite, sheet, 52, 2)
    expect(s).toContain('background-image: url("asset://champion0.png")')
    expect(s).toContain('background-size: 480px 144px')
    expect(s).toContain('background-position: -96px -48px')
  })
  it('scales sheet and offset by inner size / 48', () => {
    // size 26, 1 px frame → 24 px inner → scale 0.5.
    const s = iconStyle(sprite, sheet, 26, 1)
    expect(s).toContain('background-size: 240px 72px')
    expect(s).toContain('background-position: -48px -24px')
  })
  it('accounts for the frame so the icon fills only the inner box', () => {
    const s = iconStyle(sprite, sheet, 34, 2)
    expect(s).toContain('width: 30px')
    expect(s).toContain('height: 30px')
  })
  it('escapes quotes in the url', () => {
    expect(iconStyle(sprite, { ...sheet, url: 'a"b' }, 52, 2)).toContain('url("a\\"b")')
  })
})

describe('useSquare', () => {
  it('switches champions to the full square from 64 px', () => {
    expect(useSquare('champion', 63)).toBe(false)
    expect(useSquare('champion', 64)).toBe(true)
  })
  it('keeps items on the sprite sheets at every size', () => {
    expect(useSquare('item', 96)).toBe(false)
  })
})

describe('ariaLabel', () => {
  it('names the icon and marks bans', () => {
    expect(ariaLabel('Ahri', false)).toBe('Ahri')
    expect(ariaLabel('Ahri', true)).toBe('Banned Ahri')
  })
})


const lookup: IconLookup = {
  index: {
    version: '16.23.1',
    champions: { Ahri: { name: 'Ahri', sprite } },
    items: { '3075': { name: 'Thornmail', sprite: { sheet: 'item0.png', x: 0, y: 0, w: 48, h: 48 } } },
  },
  sheets: { 'champion0.png': sheet },
  squares: {},
}

describe('resolveIcon', () => {
  it('draws a known champion from its sheet', () => {
    const r = resolveIcon(lookup, 'champion', 'Ahri', 26)
    expect(r.mode).toBe('sprite')
    expect(r.label).toBe('Ahri')
  })
  it('falls back to initials while the sheet is missing', () => {
    const r = resolveIcon(lookup, 'item', '3075', 32)
    expect(r).toMatchObject({ mode: 'initials', text: 'Th', label: 'Thornmail' })
  })
  it('falls back to initials of the raw name for unknown icons', () => {
    const r = resolveIcon(lookup, 'champion', 'Brandnewchamp', 26)
    expect(r).toMatchObject({ mode: 'initials', text: 'Br', label: 'Brandnewchamp' })
  })
  it('falls back to initials before the index has loaded', () => {
    expect(resolveIcon({ index: null, sheets: {}, squares: {} }, 'champion', 'Ahri', 26).mode).toBe('initials')
  })
  it('uses the full square at 64 px once it is cached, the sprite until then', () => {
    expect(resolveIcon(lookup, 'champion', 'Ahri', 96).mode).toBe('sprite')
    const withSquare = { ...lookup, squares: { Ahri: 'asset://Ahri.png' } }
    expect(resolveIcon(withSquare, 'champion', 'Ahri', 96)).toMatchObject({ mode: 'square', url: 'asset://Ahri.png' })
    expect(resolveIcon(withSquare, 'champion', 'Ahri', 48).mode).toBe('sprite')
  })
})
