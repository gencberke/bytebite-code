import { until } from '../codex-app.mjs'

/** Forks from the last reply that offers it. The action shows on hover, so it is pressed in the page. */
export const clickLatestFork = (browser) =>
  until(
    () =>
      browser.execute(() => {
        const action = [...document.querySelectorAll('button[aria-label="Fork from this response"]')].at(-1)
        action?.click()
        return Boolean(action)
      }),
    'the latest reply offers Fork'
  )
