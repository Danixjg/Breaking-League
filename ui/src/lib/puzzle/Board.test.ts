// @vitest-environment jsdom
import { flushSync, mount, unmount } from 'svelte'
import { afterEach, expect, it, vi } from 'vitest'
import Board from './Board.svelte'
import { start } from './engine'
import { DRAGON_SETUP } from './puzzles'

vi.mock('../iconStore.svelte', () => ({
  iconStore: () => ({ lookup: { index: null, sheets: {}, squares: {} }, load() {}, square() {} }),
}))

const bounds = { min: { x: 0, y: -300 }, max: { x: 15000, y: 14700 } }
let mounted: ReturnType<typeof mount>[] = []
afterEach(() => {
  mounted.forEach((m) => unmount(m))
  mounted = []
  document.body.innerHTML = ''
})

function board(ondrop = vi.fn()) {
  const target = document.createElement('div')
  document.body.append(target)
  mounted.push(mount(Board, { target, props: { puzzle: DRAGON_SETUP, run: start(DRAGON_SETUP), size: 600, bounds, mapUrl: null, ondrop } }))
  flushSync()
  return { target, ondrop }
}

function key(el: Element, k: string) {
  el.dispatchEvent(new KeyboardEvent('keydown', { key: k, bubbles: true }))
  flushSync()
}

it('the piece to move can be played with the keyboard', () => {
  const { target, ondrop } = board()
  const vi_ = target.querySelector<HTMLElement>('[aria-label^="Drag Vi"]')!
  expect(vi_.tabIndex).toBe(0)
  // Two steps east, one north, then drop: exact map units, no pixel rounding.
  key(vi_, 'ArrowRight')
  key(vi_, 'ArrowRight')
  key(vi_, 'ArrowUp')
  expect(ondrop).not.toHaveBeenCalled()
  key(vi_, 'Enter')
  expect(ondrop).toHaveBeenCalledWith('vi', { x: 4300 + 500, y: 7700 + 250 })
})

it('Escape puts the piece back without a move', () => {
  const { target, ondrop } = board()
  const vi_ = target.querySelector<HTMLElement>('[aria-label^="Drag Vi"]')!
  key(vi_, 'ArrowLeft')
  key(vi_, 'Escape')
  key(vi_, 'Enter')
  // Enter with nothing moved is not a move.
  expect(ondrop).not.toHaveBeenCalled()
})

it('pieces that are not to move are not focusable', () => {
  const { target } = board()
  const ahri = target.querySelector<HTMLElement>('[aria-label^="Ahri"]')!
  expect(ahri.tabIndex).toBe(-1)
})

it('each board has its own fog mask', () => {
  const a = board().target.querySelector('mask')!.id
  const b = board().target.querySelector('mask')!.id
  expect(a).not.toBe(b)
})
