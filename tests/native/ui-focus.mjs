import assert from 'node:assert/strict'
import { mkdir, writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import { CodexApp, until } from './codex-app.mjs'
import { passiveStartup } from './durable-history.mjs'

const sectionSelector = (name) => `//section[h2[normalize-space()="${name}"]]`

export async function runUiFocusAcceptance({ service, binary, run, only }) {
  await mkdir(run, { recursive: true })
  const results = []
  const errors = []
  const scenario = async (id, theme, motion, body) => {
    if (only && only !== id) return
    const app = new CodexApp(service, binary, run, `${id}-${theme}-${motion}`, 'fixture-only')
    app.result.case = id
    app.result.theme = theme
    app.result.motion = motion
    app.result.actions = []
    app.result.unverified = []
    try {
      await app.run(async () => {
        const browser = app.browser
        const origin = await browser.getUrl()
        await browser.setWindowSize(1280, 850)
        app.result.viewport = await browser.execute(() => ({
          width: innerWidth,
          height: innerHeight,
          scale: devicePixelRatio
        }))
        const fixture = async (file, name) => {
          await browser.url(
            new URL(`/fixtures.html?file=components/${file}&state=${name}&theme=${theme}&motion=${motion}`, origin).href
          )
          await browser.$('[data-fixture-state="ready"]').waitForDisplayed({ timeout: 15000 })
          const section = browser.$(sectionSelector(name))
          await section.scrollIntoView({ block: 'start' })
          return section
        }
        const pathFor = async (element) => {
          const path = []
          let node = await element
          while (node?.elementId && node.parent) {
            path.unshift({ selector: node.selector, index: node.index ?? 0 })
            node = await node.parent
          }
          return path
        }
        const focused = async (element) =>
          browser.execute(
            (path) => {
              let target = document
              for (const step of path) {
                target =
                  step.selector.startsWith('//') || step.selector.startsWith('.//')
                    ? document
                        .evaluate(step.selector, target, null, XPathResult.ORDERED_NODE_SNAPSHOT_TYPE, null)
                        .snapshotItem(step.index)
                    : target.querySelectorAll(step.selector)[step.index]
              }
              return document.activeElement === target
            },
            await pathFor(element)
          )
        const tabTo = async (element, section) => {
          if (section) await section.$('h2').click()
          for (let count = 0; count < 4; count++) {
            if (await focused(element)) return
            await browser.keys('Tab')
          }
          return false
        }
        const observe = async (element) =>
          browser.execute(
            (path) => {
              let target = document
              for (const step of path) {
                target =
                  step.selector.startsWith('//') || step.selector.startsWith('.//')
                    ? document
                        .evaluate(step.selector, target, null, XPathResult.ORDERED_NODE_SNAPSHOT_TYPE, null)
                        .snapshotItem(step.index)
                    : target.querySelectorAll(step.selector)[step.index]
              }
              const style = getComputedStyle(target)
              const rect = target.getBoundingClientRect()
              let effectiveOpacity = 1
              for (let ancestor = target; ancestor; ancestor = ancestor.parentElement)
                effectiveOpacity *= Number(getComputedStyle(ancestor).opacity)
              return {
                html: target.outerHTML,
                tag: target.tagName,
                label: target.getAttribute('aria-label'),
                text: target.textContent,
                focused: document.activeElement === target,
                focusVisible: target.matches(':focus-visible'),
                hovered: target.matches(':hover'),
                expanded: target.getAttribute('aria-expanded'),
                current: target.getAttribute('aria-current'),
                effectiveOpacity,
                opacity: style.opacity,
                background: style.backgroundColor,
                shadow: style.boxShadow,
                outline: style.outline,
                active: {
                  tag: document.activeElement?.tagName,
                  role: document.activeElement?.getAttribute('role'),
                  label: document.activeElement?.getAttribute('aria-label'),
                  text: document.activeElement?.textContent?.slice(0, 160)
                },
                rect: { x: rect.x, y: rect.y, width: rect.width, height: rect.height }
              }
            },
            await pathFor(element)
          )
        const capture = async (step, element, note) => {
          await element.waitForExist()
          await browser.executeAsync((done) => {
            document.body.getBoundingClientRect()
            Promise.all(
              document
                .getAnimations()
                .filter((animation) => animation.effect?.getTiming().iterations !== Infinity)
                .map((animation) => animation.finished.catch(() => {}))
            ).then(() => requestAnimationFrame(() => requestAnimationFrame(done)))
          })
          const screenshot = `${step}.png`
          await browser.saveScreenshot(join(app.output, screenshot))
          const state = await observe(element)
          app.result.actions.push({
            step,
            url: await browser.getUrl(),
            target: state.html,
            note,
            observed: state,
            screenshot
          })
          return state
        }
        const focusEvidence = async (step, element, section) => {
          await tabTo(element, section)
          const state = await capture(step, element, 'WebDriver Tab attempt; no injected focus or classes')
          if (!state.focused || !state.focusVisible) {
            app.result.unverified.push({
              scope: step,
              prerequisite:
                'Embedded driver dispatches untrusted Tab without browser focus traversal; trusted keyboard modality unavailable'
            })
            return false
          }
          assert.ok(state.shadow !== 'none' || !state.outline.startsWith('0px'), `${step}: visible focus indicator`)
          return true
        }
        const hoverEvidence = async (step, element) => {
          await element.scrollIntoView({ block: 'center' })
          await element.moveTo()
          const state = await capture(step, element, 'WebDriver pointer move; no injected hover classes')
          if (!state.hovered)
            app.result.unverified.push({
              scope: step,
              prerequisite: 'Embedded driver synthesizes pointer events without moving the native pointer / CSS :hover'
            })
          return state
        }
        try {
          // D-39 runs one passive startup check on launch; fence it, then require zero traffic.
          // The helper records a relaunch assertion; this case states its own below.
          const startup = await passiveStartup(app, [])
          app.result.assertions.pop()
          await body({ app, browser, fixture, tabTo, focused, observe, capture, focusEvidence, hoverEvidence })
          assert.deepEqual(await app.records(), startup, 'Fixture interaction must never contact a provider')
          app.result.assertions.push('One passive startup check on launch; fixture interaction contacted no provider')
          app.result.componentChecks = 'passed'
        } catch (error) {
          await browser.saveScreenshot(join(app.output, 'fixture-failure.png')).catch(() => {})
          await writeFile(
            join(app.output, 'fixture-failure-dom.html'),
            await browser.getPageSource().catch(() => 'unavailable')
          )
          throw error
        } finally {
          await browser.url(origin)
          await browser.$('[data-engine-ready="true"]').waitForExist({ timeout: 15000 })
        }
      })
      if (app.result.unverified.length) app.result.status = 'unverified'
    } catch (error) {
      errors.push(`${app.id}: ${error}`)
    } finally {
      results.push(app.result)
      await writeFile(join(app.output, 'result.json'), JSON.stringify(app.result, null, 2))
      await writeFile(join(run, 'results.json'), JSON.stringify(results, null, 2))
    }
  }
  for (const theme of ['light', 'dark']) {
    await scenario(
      'F1',
      theme,
      'reduced',
      async ({ browser, fixture, focusEvidence, hoverEvidence, capture, tabTo }) => {
        for (const variant of ['row', 'card']) {
          const section = await fixture(`session-list/session-${variant}`, 'keyboardAndPointer')
          const surfaces = await section.$$('[role="button"]')
          assert.equal(surfaces.length, 2)
          assert.equal(await surfaces[0].getAttribute('aria-current'), 'true')
          assert.equal(await surfaces[1].getAttribute('aria-current'), null)
          await capture(
            `${variant}-selected-idle`,
            surfaces[0],
            'Selected and unselected siblings remain distinguishable'
          )
          await hoverEvidence(`${variant}-hover`, surfaces[1])
          const keyboard = await focusEvidence(`${variant}-keyboard-focus`, surfaces[1], section)
          if (keyboard) await browser.keys('Enter')
          else await surfaces[1].click()
          assert.equal(await section.$('output[aria-label="Selection count"]').getText(), '1')
          assert.equal(await surfaces[1].getAttribute('aria-current'), 'true')
          await capture(
            `${variant}-selected`,
            surfaces[1],
            keyboard
              ? 'Enter selects the focused surface'
              : 'Pointer click selects; keyboard traversal remains unverified'
          )
          if (keyboard) {
            await browser.keys('Space')
            assert.equal(await section.$('output[aria-label="Selection count"]').getText(), '2')
          }
          const child = surfaces[0].$('button[aria-expanded]')
          await tabTo(child, section)
          const selections = await section.$('output[aria-label="Selection count"]').getText()
          if (keyboard) await browser.keys('Enter')
          else await child.click()
          assert.equal(await child.getAttribute('aria-expanded'), 'true')
          assert.equal(await section.$('output[aria-label="Selection count"]').getText(), selections)
          await capture(
            `${variant}-child-open`,
            child,
            keyboard
              ? 'Child keyboard disclosure does not select its parent'
              : 'Child pointer disclosure does not select its parent'
          )
          if (keyboard) await browser.keys('Space')
          else await child.click()
          assert.equal(await child.getAttribute('aria-expanded'), 'false')
          assert.equal(await section.$('output[aria-label="Selection count"]').getText(), selections)
          await child.click()
          assert.equal(await child.getAttribute('aria-expanded'), 'true')
          assert.equal(await section.$('output[aria-label="Selection count"]').getText(), selections)
          await capture(`${variant}-child-pointer-open`, child, 'Child pointer disclosure does not select its parent')
        }
      }
    )
    for (const motion of ['full', 'reduced'])
      await scenario(
        'F2',
        theme,
        motion,
        async ({ browser, fixture, focusEvidence, hoverEvidence, capture, focused }) => {
          const section = await fixture('session-timeline/tool-run', 'foldedRuns')
          const disclosure = section.$('[data-slot="reasoning-row"] > button')
          await hoverEvidence('reasoning-hover', disclosure)
          const keyboard = await focusEvidence('reasoning-focus', disclosure, section)
          assert.equal(await disclosure.getAttribute('aria-expanded'), 'false')
          if (keyboard) await browser.keys('Enter')
          else await disclosure.click()
          assert.equal(await disclosure.getAttribute('aria-expanded'), 'true')
          assert.ok(await focused(disclosure))
          await capture(
            'reasoning-expanded',
            disclosure,
            keyboard ? 'Expanded by Enter; focus retained' : 'Pointer expansion; keyboard default activation unverified'
          )
          if (keyboard) await browser.keys('Space')
          else await disclosure.click()
          assert.equal(await disclosure.getAttribute('aria-expanded'), 'false')
          assert.ok(await focused(disclosure))
          await capture(
            'reasoning-collapsed',
            disclosure,
            keyboard ? 'Collapsed by Space; focus retained' : 'Pointer collapse with focus retained'
          )
          const tool = section.$('[data-slot="tool-run"] > span > button[aria-expanded]')
          // The tool disclosure's own focus decides how it is driven, not the reasoning row's.
          const toolKeyboard = await focusEvidence('tool-focus', tool, section)
          assert.equal(await tool.getAttribute('aria-expanded'), 'false')
          if (toolKeyboard) await browser.keys('Enter')
          else await tool.click()
          assert.equal(await tool.getAttribute('aria-expanded'), 'true')
          assert.ok(await focused(tool))
          await capture(
            'tool-expanded',
            tool,
            toolKeyboard ? 'Tool calls displayed by keyboard disclosure' : 'Tool calls displayed by pointer disclosure'
          )
          if (toolKeyboard) await browser.keys('Space')
          else await tool.click()
          assert.equal(await tool.getAttribute('aria-expanded'), 'false')
          assert.ok(await focused(tool))
        }
      )
    await scenario('F3', theme, 'reduced', async ({ app, browser, fixture, focusEvidence, hoverEvidence, capture }) => {
      const diagnostic = await browser.execute(() => ({
        secureContext: isSecureContext,
        clipboard: typeof navigator.clipboard,
        writeText: typeof navigator.clipboard?.writeText
      }))
      app.result.clipboardEnvironment = diagnostic
      const user = await fixture('session-timeline/user-message', 'sentSendingFailed')
      const message = user.$('button[aria-label="Copy message"]')
      await hoverEvidence('message-copy-hover', message)
      await focusEvidence('message-copy-focus', message, user)
      const code = await fixture('session-timeline/chat-markdown', 'proseCodeAndTable')
      const buttons = await code.$$('button[aria-label="Copy code"]')
      assert.equal(buttons.length, 2)
      for (let index = 0; index < buttons.length; index++) {
        await hoverEvidence(`code-${index}-copy-hover`, buttons[index])
        await focusEvidence(`code-${index}-copy-focus`, buttons[index], code)
      }
      const reply = code.$('[data-slot="assistant-message"] > div:last-child > button')
      assert.equal(await reply.getAttribute('aria-label'), 'Copy reply')
      await focusEvidence('reply-copy-focus', reply, code)
      await browser.execute(() => {
        window.__fixtureClipboardErrors = []
        window.addEventListener('unhandledrejection', (event) =>
          window.__fixtureClipboardErrors.push({ name: event.reason?.name, message: event.reason?.message })
        )
      })
      await reply.click()
      const copied = await until(
        async () => (await reply.getAttribute('aria-label')) === 'Copied',
        'native clipboard confirmation',
        1800
      ).then(
        () => true,
        () => false
      )
      if (copied) {
        const confirmation = await capture(
          'reply-copied-confirmation',
          reply,
          'Native pointer command completed the clipboard write'
        )
        assert.equal(confirmation.label, 'Copied')
        app.result.clipboardConfirmed = true
      } else {
        const errors = await browser.execute(() => window.__fixtureClipboardErrors)
        app.result.clipboardErrors = errors
        app.result.unverified.push({
          scope: 'clipboard write and Copied confirmation',
          prerequisite: { ...diagnostic, errors }
        })
        await capture('reply-clipboard-unverified', reply, 'No clipboard permission or implementation was substituted')
      }
    })
    await scenario('F4', theme, 'reduced', async ({ app, browser, fixture, focusEvidence, capture, focused }) => {
      let section = await fixture('session-list/session-menu', 'rightClickForMenu')
      const contextTrigger = section.$('[role="button"]')
      await focusEvidence('context-trigger-focus', contextTrigger, section)
      await contextTrigger.click()
      await contextTrigger.click({ button: 'right' })
      const contextOpened = await browser.$('[role="menu"]').isExisting()
      if (!contextOpened) {
        app.result.unverified.push({
          scope: 'native context-menu opening/navigation/focus return',
          prerequisite:
            'Embedded pointer events do not generate a browser contextmenu default action; trusted Shift+F10 unavailable'
        })
        await capture('context-menu-unverified', contextTrigger, 'No injected contextmenu event or forced menu state')
      } else await browser.keys('Escape')
      section = await fixture('session-tabs/session-tab-strip', 'openSessions')
      const trigger = section.$('[data-current="true"]').$('button[aria-label^="Session actions: "]')
      await trigger.scrollIntoView({ block: 'center' })
      await trigger.click()
      await browser.keys('ArrowDown')
      const menu = browser.$('[role="menu"]')
      await menu.waitForDisplayed({ timeout: 3000 })
      await browser.keys('ArrowDown')
      await capture(
        'session-tab-menu-component-navigation',
        menu,
        'Synthetic WebDriver ArrowDown exercises component event handling; not OS keyboard acceptance'
      )
      await browser.keys('Escape')
      await until(async () => !(await menu.isExisting()), 'Session tab menu dismissed')
      assert.ok(await focused(trigger), 'Esc component handler returns focus to the Session tab menu trigger')
      await capture('session-tab-trigger-return', trigger, 'Component focus return after synthetic Escape')
      section = await fixture('session-list/session-menu', 'renamingInPlace')
      const input = section.$('input[aria-label="Session title"]')
      await input.waitForDisplayed()
      await capture('rename-autofocus', input, 'Existing fixture/production editor autofocus')
      await input.setValue('UI focus fixture rename')
      await browser.keys('Enter')
      await until(async () => !(await input.isExisting()), 'fixture rename committed')
      assert.equal(await section.$('[role="button"]').getAttribute('aria-label'), 'UI focus fixture rename')
      await capture(
        'rename-committed',
        section.$('[role="button"]'),
        'Synthetic Enter exercises existing editor commit handler'
      )
      section = await fixture('session-list/session-menu', 'renamingInPlace')
      const cancelling = section.$('input[aria-label="Session title"]')
      await cancelling.waitForDisplayed()
      const original = await section.$('[role="button"]').getAttribute('aria-label')
      await cancelling.setValue('Do not commit this fixture rename')
      await browser.keys('Escape')
      await until(async () => !(await cancelling.isExisting()), 'fixture rename cancelled')
      assert.equal(await section.$('[role="button"]').getAttribute('aria-label'), original)
      await capture(
        'rename-cancelled',
        section.$('[role="button"]'),
        'Synthetic Escape exercises existing editor cancellation handler'
      )
      await fixture('session-list/session-menu', 'deleteWithWorktree')
      const dialog = browser.$('[role="dialog"]')
      await dialog.waitForDisplayed()
      await capture('fixture-delete-dialog', dialog, 'Existing fixture confirmation; no destructive action')
      await dialog.$('button=Cancel').click()
      await until(async () => !(await dialog.isExisting()), 'fixture deletion cancelled')
    })
    await scenario('F5', theme, 'reduced', async ({ browser, fixture, focusEvidence, capture, focused }) => {
      const section = await fixture('session-search/session-search', 'palette')
      const trigger = section.$('button')
      await focusEvidence('search-trigger-focus', trigger, section)
      await trigger.click()
      const dialog = browser.$('[role="dialog"]')
      await dialog.waitForDisplayed()
      const input = dialog.$('input')
      await until(async () => await focused(input), 'palette input autofocus')
      await capture(
        'search-input-focus',
        input,
        'Component autofocuses its search field after a synthetic pointer command'
      )
      await input.setValue('reader')
      await until(
        async () => (await dialog.$$('[role="option"]')).length > 1,
        'fixture query produces sample session/message results'
      )
      await browser.keys('ArrowDown')
      const first = await input.getAttribute('aria-activedescendant')
      assert.ok(first)
      await browser.keys('ArrowDown')
      const second = await input.getAttribute('aria-activedescendant')
      assert.notEqual(second, first)
      await capture(
        'search-result-keyboard',
        input,
        'Synthetic ArrowDown exercises active fixture-result handling; OS keyboard unverified'
      )
      await browser.keys('Escape')
      await until(async () => !(await dialog.isExisting()), 'palette dismissed')
      assert.ok(await focused(trigger), 'Esc returns focus to the palette opener')
      await capture(
        'search-trigger-return',
        trigger,
        'Component Escape handling dismisses palette and returns focus; OS keyboard unverified'
      )
      await trigger.click()
      const reopened = browser.$('[role="dialog"]')
      await reopened.waitForDisplayed()
      await browser.keys('ArrowDown')
      await browser.keys('Enter')
      await until(async () => !(await reopened.isExisting()), 'selected fixture result closes palette')
      assert.ok(await focused(trigger), 'Result activation returns focus to opener')
      await capture(
        'search-selection-return',
        trigger,
        'Component result activation closes palette and restores opener; OS keyboard unverified'
      )
    })
    for (const motion of ['full', 'reduced'])
      await scenario(
        'F6',
        theme,
        motion,
        async ({ browser, fixture, focusEvidence, hoverEvidence, capture, focused }) => {
          const section = await fixture('status-bar/status-bar', 'working')
          const settings = section.$('button[aria-label="Settings"]')
          await hoverEvidence('settings-hover', settings)
          await focusEvidence('settings-focus', settings, section)
          const usage = section.$('button[aria-label^="Resource usage"]')
          await hoverEvidence('resources-hover', usage)
          await focusEvidence('resources-focus', usage, section)
          await usage.click()
          const popover = browser.$('[data-slot="popover-content"]')
          await popover.waitForDisplayed()
          await capture('resources-open', popover, 'Resource popover opened by synthetic pointer command')
          await browser.keys('Escape')
          await until(async () => !(await popover.isExisting()), 'resource popover dismissed')
          assert.ok(await focused(usage))
          await capture(
            'resources-return-focus',
            usage,
            'Component synthetic Escape handling returns focus to resource trigger'
          )
          const awake = section.$('button[aria-label^="Keep computer awake"]')
          await hoverEvidence('keep-awake-hover', awake)
          await focusEvidence('keep-awake-focus', awake, section)
          await awake.click()
          await browser.keys('ArrowDown')
          const menu = browser.$('[role="menu"]')
          await menu.waitForDisplayed()
          await browser.keys('ArrowDown')
          await capture('keep-awake-open', menu, 'Component synthetic ArrowDown navigation; no OS keep-awake action')
          await browser.keys('Escape')
          await until(async () => !(await menu.isExisting()), 'keep-awake menu dismissed')
          assert.ok(await focused(awake))
          await capture(
            'keep-awake-return-focus',
            awake,
            'Component synthetic Escape handling returns focus to menu trigger'
          )
        }
      )
  }
  assert.ok(results.length, `No fixture case selected: ${only}`)
  if (errors.length) throw new Error(JSON.stringify({ errors }))
  const unverified = results.filter((r) => r.status === 'unverified').map((r) => r.id)
  if (unverified.length) {
    const error = new Error(
      JSON.stringify({
        unverified,
        reason: 'Trusted native pointer/keyboard input is unavailable; component checks passed separately'
      })
    )
    error.code = 'NATIVE_INPUT_UNVERIFIED'
    throw error
  }
}
