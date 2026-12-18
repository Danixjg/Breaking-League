// @vitest-environment jsdom
import { expect, it, vi } from 'vitest'
import { mount, tick, unmount } from 'svelte'
import Builds from './Builds.svelte'

const buildPlan = vi.hoisted(() => vi.fn())
vi.mock('../lib/bindings', () => ({ commands: { buildPlan } }))
vi.mock('../lib/nav.svelte', () => ({ nav: { current: { params: {} } } }))
vi.mock('../lib/iconStore.svelte', () => ({
  iconStore: () => ({ lookup: { index: null, sheets: {}, squares: {} }, load() {}, square() {} }),
}))
vi.mock('../lib/libraryStore', () => ({
  loadLibrary: async () => ({
    champions: [{ id: 'Malphite', name: 'Malphite', tags: [], roles: [] }],
  }),
}))

it('requests a lane-specific plan and clears it when the enemy is removed', async () => {
  buildPlan.mockImplementation(async (_me, _role, _enemies, lane) => ({
    champion: { champion: 'KSante', name: 'K’Sante' },
    role: 'Top',
    profile: { magic: 0, physical: 0, utility: 0, traits: [], bucket: 'Mixed' },
    notes: [], core: [], comparison: [],
    situational: lane ? [{ item: 1, name: 'Boots', reason: 'vs ' + lane, sample: 30, rate: 80 }] : [],
  }))
  const target = document.createElement('div')
  const app = mount(Builds, { target })
  try {
    await vi.waitFor(() => expect(target.querySelector('button[title="Malphite"]')).toBeTruthy())
    const pick = () => target.querySelector<HTMLButtonElement>('button[title="Malphite"]')!.click()
    pick()
    await tick()
    const select = target.querySelector<HTMLSelectElement>('select[aria-label="Lane opponent"]')!
    select.value = 'Malphite'
    select.dispatchEvent(new Event('change', { bubbles: true }))
    await vi.waitFor(() => expect(target.textContent).toContain('vs Malphite'))
    expect(buildPlan).toHaveBeenLastCalledWith('KSante', null, ['Malphite'], 'Malphite')
    target.querySelector<HTMLButtonElement>('button[title="Remove"]')!.click()
    await vi.waitFor(() => expect(target.textContent).not.toContain('vs Malphite'))
    expect(buildPlan).toHaveBeenLastCalledWith('KSante', null, [], null)
    pick()
    await tick()
    expect(buildPlan).toHaveBeenLastCalledWith('KSante', null, ['Malphite'], null)
  } finally {
    await unmount(app)
  }
})
