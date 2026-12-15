/**
 * Makes a stale element fail on Windows as it does on macOS. The embedded driver's element reads
 * and clicks run as WebView2 scripts, and WebView2 reports a script that threw as a null result:
 * a read through a node the page has replaced returns null, '' or false, and a click on it does
 * nothing, where the W3C answer is "stale element reference". webdriverio looks such an element
 * up again and repeats the command, so a case that keeps a handle across a re-render works the
 * same on both platforms.
 *
 * A read is confirmed after it runs: a node that is attached afterwards was attached while it was
 * read. A click or clear is confirmed before it runs, so a click that itself replaces the node is
 * never repeated. The driver's script command reports errors, so the confirmation uses it. The
 * commands are replaced on elements, where webdriverio's stale-element retry wraps them.
 */
const ELEMENT = 'element-6066-11e4-a52e-4f735466cecf'
const READS = [
  'getElementAttribute',
  'getElementProperty',
  'getElementText',
  'getElementTagName',
  'getElementRect',
  'getElementCSSValue',
  'isElementEnabled',
  'isElementSelected'
]
const ACTIONS = ['elementClick', 'elementClear']

const attached = (browser, elementId) =>
  browser.execute(
    function (element) {
      if (!element.isConnected) throw new Error('stale element reference: element is not attached to the page document')
    },
    { [ELEMENT]: elementId }
  )

/** Installs the confirmation on a session of the Windows embedded driver; elsewhere does nothing. */
export function reportStaleElements(browser) {
  if (process.platform !== 'win32') return
  for (const name of READS)
    browser.overwriteCommand(
      name,
      async function (original, elementId, ...rest) {
        const value = await original(elementId, ...rest)
        await attached(browser, elementId)
        return value
      },
      true
    )
  for (const name of ACTIONS)
    browser.overwriteCommand(
      name,
      async function (original, elementId, ...rest) {
        await attached(browser, elementId)
        return original(elementId, ...rest)
      },
      true
    )
}
