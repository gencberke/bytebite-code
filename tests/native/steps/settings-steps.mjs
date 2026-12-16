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
