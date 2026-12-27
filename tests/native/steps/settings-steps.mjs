/** Open a compact Settings choice by keyboard, then activate the named radio item. */
export async function chooseSetting(browser, label, value) {
  const trigger = browser.$(`button[aria-label^="${label}, "]`)
  await trigger.waitForDisplayed()
  if ((await trigger.getText()) === value) return
  await trigger.scrollIntoView({ block: 'center' })
  await browser.execute((button) => button.focus(), await trigger)
  await browser.keys('Enter')
  const option = browser.$(`//*[@role="menuitemradio" and normalize-space(.)="${value}"]`)
  await option.waitForDisplayed()
  await option.click()
  await browser.$('[role="menuitemradio"]').waitForExist({ reverse: true })
}

/** Pick a scene from the drawings on the Scene page. */
export async function chooseScene(browser, name) {
  const tile = sceneTile(browser, name)
  await tile.waitForDisplayed()
  await tile.scrollIntoView({ block: 'center' })
  await tile.click()
  await browser.waitUntil(async () => (await tile.getAttribute('aria-checked')) === 'true')
}

export const sceneTile = (browser, name) => browser.$(`[role="radiogroup"][aria-label="Scene"] button[title="${name}"]`)

/** The words of every option a Settings choice offers. */
export async function settingOptions(browser, label) {
  const trigger = browser.$(`button[aria-label^="${label}, "]`)
  await trigger.waitForDisplayed()
  await trigger.scrollIntoView({ block: 'center' })
  await browser.execute((button) => button.focus(), await trigger)
  await browser.keys('Enter')
  await browser.$('[role="menuitemradio"]').waitForDisplayed()
  const options = await browser.execute(() =>
    [...document.querySelectorAll('[role="menuitemradio"]')].map((option) => option.textContent.trim())
  )
  await browser.keys('Escape')
  await browser.$('[role="menuitemradio"]').waitForExist({ reverse: true })
  return options
}
