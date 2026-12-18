import { expect, it, vi } from 'vitest'
import { watchReviewIndex, latestRequest } from './reviewResources'

function event() {
  const stop = vi.fn()
  let emit = () => {}
  return {
    listen: async (fn: () => void) => {
      emit = fn
      return stop
    },
    emit: () => emit(),
    stop,
  }
}

it('refreshes the mounted index on late assets and games, rejecting stale replies', async () => {
  const sheetsReady = event()
  const gamesReady = event()
  const show = vi.fn()
  const error = vi.fn()
  let resolveOld!: (value: string | null) => void
  const old = new Promise<string | null>((resolve) => { resolveOld = resolve })
  const load = vi.fn(async (): Promise<string | null> => null)
  const dispose = watchReviewIndex({ gamesReady, sheetsReady }, load, show, error)
  await vi.waitFor(() => expect(show).toHaveBeenCalledWith(null))
  load.mockReturnValueOnce(old).mockResolvedValue('/cache/map.png')
  gamesReady.emit()
  sheetsReady.emit()
  await vi.waitFor(() => expect(show).toHaveBeenLastCalledWith('/cache/map.png'))
  resolveOld(null)
  await old
  await Promise.resolve()
  expect(show).toHaveBeenCalledTimes(2)
  dispose()
  await Promise.resolve()
  expect(gamesReady.stop).toHaveBeenCalledOnce()
  expect(sheetsReady.stop).toHaveBeenCalledOnce()
  expect(error).not.toHaveBeenCalled()
})

it('drops an old sync after changing games or attaching a different recording', async () => {
  const current = latestRequest()
  const first = current.begin()
  const nextGame = current.begin()
  expect(first()).toBe(false)
  expect(nextGame()).toBe(true)
  const nextVideo = current.begin()
  expect(nextGame()).toBe(false)
  expect(nextVideo()).toBe(true)
})
