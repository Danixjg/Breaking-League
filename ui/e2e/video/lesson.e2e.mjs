// Opens the generated 10 s clip, seeks to 5.0 s, then runs one lesson step
// (play → auto-pause → question → answer → reveal) over the video.
/* global browser, $, expect */

const FRAME_S = 1 / 30 // the clip is 30 fps

/** Calls a method on the lab's player (exposed as window.__videoLab). No eval: the CSP forbids it. */
const player = (method, ...args) =>
  browser.executeAsync(
    (m, a, done) => {
      const p = window.__videoLab?.player
      if (!p) return done(null)
      Promise.resolve(p[m](...a)).then(
        (v) => done(v ?? null),
        (e) => done(`error: ${e}`),
      )
    },
    method,
    args,
  )

describe('video lesson', () => {
  it('seeks within one frame and runs a lesson step to the reveal', async () => {
    await browser.execute(() => {
      location.hash = '#/video-lab'
    })
    await $('[data-testid="attach"]').click()
    await expect($('[data-testid="video-file"]')).toHaveText('clip.mp4')
    await browser.waitUntil(async () => (await player('duration')) > 9.5, {
      timeoutMsg: 'clip metadata never loaded',
    })

    await player('seek', 5.0)
    const pos = await player('position')
    expect(Math.abs(pos - 5.0)).toBeLessThanOrEqual(FRAME_S)

    // Sync: the clip starts at game time 0:00.
    await player('seek', 0)
    await $('[data-testid="anchor-GameStart"]').click()
    await browser.waitUntil(async () => (await $('[data-testid="video-time"]').getText()).includes('game 0:00'))

    // The step plays 0:05 → 0:08, pauses and asks.
    await $('[data-testid="lesson-start"]').click()
    await $('[data-testid="lesson-prompt"]').waitForDisplayed({ timeout: 30_000 })
    const pausedAt = await player('position')
    expect(pausedAt).toBeGreaterThanOrEqual(8 - FRAME_S)
    expect(pausedAt).toBeLessThan(8.5)

    await $('[data-testid^="choice-"]').click()
    await $('[data-testid="lesson-reveal"]').waitForDisplayed()
    await expect($('[data-testid="lesson-text"]')).toHaveText(expect.stringContaining('Pros in this spot'))
  })
})
