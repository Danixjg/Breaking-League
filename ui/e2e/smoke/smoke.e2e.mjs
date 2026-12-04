// Smoke test: the app starts, every screen opens from the nav bar, and the
// Riot notice is in the footer on each.
/* global browser, $, $$, expect */

// Nav label → heading the screen shows first (Review shows its game list).
const SCREENS = [
  ['Draft', 'Draft'],
  ['Builds', 'Builds'],
  ['Scout', 'Scout'],
  ['Review', 'Games'],
  ['Lessons', 'Lessons'],
  ['Champions', 'Library'],
  ['Settings', 'Settings'],
]

describe('smoke', () => {
  for (const [tab, heading] of SCREENS) {
    it(`opens ${tab}`, async () => {
      const button = await $(`nav[aria-label="Screens"] button=${tab}`)
      await button.click()
      await expect(button).toHaveAttribute('aria-current', 'page')
      await browser.waitUntil(
        async () => {
          for (const h of await $$('main h1, main h2')) if ((await h.getText()).trim() === heading) return true
          return false
        },
        { timeoutMsg: `${tab}: no "${heading}" heading` },
      )
      await expect($('footer')).toHaveText(expect.stringContaining("isn't endorsed by Riot Games"))
      await expect($('main .error')).not.toBeExisting()
    })
  }
})
