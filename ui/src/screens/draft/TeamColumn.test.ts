// @vitest-environment jsdom
import { flushSync, mount, unmount } from 'svelte'
import { afterEach, describe, expect, it } from 'vitest'
import type { SideView, SlotView } from '../../lib/bindings'
import TeamColumn from './TeamColumn.svelte'

const empty: SlotView = { champion: null, name: null, active: false, label: null }

let mounted: ReturnType<typeof mount>[] = []
afterEach(() => {
  mounted.forEach((m) => unmount(m))
  mounted = []
  document.body.innerHTML = ''
})

function render(team: SideView) {
  const target = document.createElement('div')
  document.body.appendChild(target)
  mounted.push(mount(TeamColumn, { target, props: { team } }))
  flushSync()
  return target
}

describe('TeamColumn', () => {
  it('shows a skipped ban as "No ban", apart from an empty slot', () => {
    const bans = Array.from({ length: 5 }, () => ({ ...empty }))
    bans[0] = { ...empty, name: 'No ban' }
    const el = render({ side: 'Blue', ours: false, bans, picks: Array.from({ length: 5 }, () => ({ ...empty })) })
    const slots = el.querySelectorAll('.bans li')
    expect(slots[0].querySelector('[aria-label="No ban"]')).not.toBeNull()
    expect(slots[0].querySelector('[title="No ban"]')).not.toBeNull()
    expect(slots[1].querySelector('[aria-label="Empty ban slot"]')).not.toBeNull()
    expect(el.querySelectorAll('[aria-label="No ban"]')).toHaveLength(1)
  })
})
