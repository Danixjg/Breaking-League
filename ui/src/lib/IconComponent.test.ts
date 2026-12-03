// @vitest-environment jsdom
import { flushSync, mount, unmount } from 'svelte'
import { afterEach, describe, expect, it, vi } from 'vitest'
import Icon from './Icon.svelte'
import { createIconStore, type IconApi } from './iconStore.svelte'

const api: IconApi = {
  iconIndex: async () => ({
    version: 'v',
    champions: {
      Ahri: { name: 'Ahri', sprite: { sheet: 'champion0.png', x: 96, y: 48, w: 48, h: 48 } },
      MissFortune: { name: 'Miss Fortune', sprite: { sheet: 'champion3.png', x: 0, y: 0, w: 48, h: 48 } },
    },
    items: {},
  }),
  iconSheets: async () => ({
    version: 'v',
    sheets: [{ sheet: 'champion0.png', path: '/c/champion0.png', width: 480, height: 144 }],
    missing: ['champion3.png'],
  }),
  championSquare: vi.fn(async (id: string) => `/c/${id}.png`),
  onSheetsReady: () => {},
  toUrl: (p) => `asset://${p}`,
}

let mounted: ReturnType<typeof mount>[] = []
afterEach(() => {
  mounted.forEach((m) => unmount(m))
  mounted = []
  document.body.innerHTML = ''
})

async function render(props: Record<string, unknown>) {
  const store = createIconStore(api)
  await store.load()
  const target = document.createElement('div')
  document.body.append(target)
  mounted.push(mount(Icon, { target, props: { store, ...props } as never }))
  flushSync()
  return target.querySelector('.icon') as HTMLElement
}

describe('<Icon>', () => {
  it('draws a champion from its sprite sheet inside a 2 px ring', async () => {
    const el = await render({ kind: 'champion', name: 'Ahri', size: 52, side: 'Blue' })
    expect(el.getAttribute('aria-label')).toBe('Ahri')
    expect(el.getAttribute('role')).toBe('img')
    expect(el.classList.contains('blue')).toBe(true)
    expect(el.style.width).toBe('52px')
    const inner = el.querySelector('.inner') as HTMLElement
    expect(inner.style.backgroundImage).toContain('asset:///c/champion0.png')
    expect(inner.style.backgroundPosition).toBe('-96px -48px')
  })

  it('renders bans in greyscale and labels them', async () => {
    const el = await render({ kind: 'champion', name: 'Ahri', size: 26, banned: true })
    expect(el.classList.contains('banned')).toBe(true)
    expect(el.getAttribute('aria-label')).toBe('Banned Ahri')
  })

  it('shows initials in the same frame while the sheet is missing', async () => {
    const el = await render({ kind: 'champion', name: 'MissFortune', size: 26 })
    expect(el.querySelector('img')).toBeNull()
    expect(el.querySelector('.initials')?.textContent).toBe('MF')
    expect(el.getAttribute('aria-label')).toBe('Miss Fortune')
  })

  it('loads the full square for large portraits', async () => {
    const el = await render({ kind: 'champion', name: 'Ahri', size: 96 })
    await vi.waitFor(() => {
      flushSync()
      expect(el.querySelector('img')).not.toBeNull()
    })
    expect(el.querySelector('img')?.getAttribute('src')).toBe('asset:///c/Ahri.png')
    expect(el.querySelector('img')?.getAttribute('alt')).toBe('')
  })
})
