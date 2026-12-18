// @vitest-environment jsdom
import { flushSync, mount, unmount } from 'svelte'
import { afterEach, expect, it, vi } from 'vitest'
import Board from './Board.svelte'
import { drop, start, type Run, type Vec2 } from './engine'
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

it('a mouse drag replaces a keyboard move in progress', () => {
  // jsdom has no pointer capture.
  HTMLElement.prototype.setPointerCapture ??= () => {}
  const { target, ondrop } = board()
  const vi_ = target.querySelector<HTMLElement>('[aria-label^="Drag Vi"]')!
  key(vi_, 'ArrowRight')
  vi_.dispatchEvent(new MouseEvent('pointerdown', { bubbles: true, clientX: 0, clientY: 0 }))
  vi_.dispatchEvent(new MouseEvent('pointerup', { bubbles: true, clientX: 0, clientY: 0 }))
  flushSync()
  expect(ondrop).toHaveBeenCalledTimes(1)
  // The keyboard move was dropped with the drag: Enter does nothing now.
  key(vi_, 'Enter')
  expect(ondrop).toHaveBeenCalledTimes(1)
})

it('after a correct keyboard move, focus goes to the next piece to move', () => {
  const target = document.createElement('div')
  document.body.append(target)
  const props = $state({
    puzzle: DRAGON_SETUP,
    run: start(DRAGON_SETUP) as Run,
    size: 600,
    bounds,
    mapUrl: null,
    ondrop: (id: string, at: Vec2) => {
      props.run = drop(DRAGON_SETUP, props.run, id, at).run
    },
  })
  mounted.push(mount(Board, { target, props }))
  flushSync()
  const vi_ = target.querySelector<HTMLElement>('[aria-label^="Drag Vi"]')!
  vi_.focus()
  // Vi (4300, 7700) to the ward spot (10400, 5500), within its 700-unit circle.
  for (let i = 0; i < 24; i++) key(vi_, 'ArrowRight')
  for (let i = 0; i < 9; i++) key(vi_, 'ArrowDown')
  key(vi_, 'Enter')
  expect(props.run.step).toBe(1)
  expect(document.activeElement?.getAttribute('aria-label')).toMatch(/^Drag Ahri/)
})

it('every keyboard move is announced with its own text', () => {
  const { target } = board()
  const vi_ = target.querySelector<HTMLElement>('[aria-label^="Drag Vi"]')!
  const said = () => target.querySelector('[role="status"]')!.textContent
  key(vi_, 'ArrowRight')
  expect(said()).toBe('Vi, 1 east of start')
  // A repeated key must change the text, or a screen reader stays silent.
  key(vi_, 'ArrowRight')
  expect(said()).toBe('Vi, 2 east of start')
  key(vi_, 'ArrowUp')
  expect(said()).toBe('Vi, 2 east and 1 north of start')
})

it('a keyboard move into the map edge says so', () => {
  const { target } = board()
  const vi_ = target.querySelector<HTMLElement>('[aria-label^="Drag Vi"]')!
  const said = () => target.querySelector('[role="status"]')!.textContent
  // Vi starts at x = 4300: 17 steps west reach x = 50, the 18th is cut short at x = 0.
  for (let i = 0; i < 17; i++) key(vi_, 'ArrowLeft')
  expect(said()).toBe('Vi, 17 west of start')
  key(vi_, 'ArrowLeft')
  expect(said()).toBe('Vi is at the map edge')
})
