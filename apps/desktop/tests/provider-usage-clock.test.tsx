import assert from 'node:assert/strict'
import { registerHooks } from 'node:module'
import test from 'node:test'
import { JSDOM } from 'jsdom'

registerHooks({
  load(url, context, nextLoad) {
    if (url.endsWith('.svg')) return { format: 'module', source: 'export default ""', shortCircuit: true }
    return nextLoad(url, context)
  }
})

test('Usage wakes at the reset on the closed icon, in the popover and in Settings', async (t) => {
  const { window } = new JSDOM('<!doctype html><div id="root"></div>', {
    url: 'http://localhost/',
    pretendToBeVisual: true
  })
  const globals = [
    'document',
    'navigator',
    'HTMLElement',
    'Element',
    'Node',
    'NodeFilter',
    'MutationObserver',
    'CustomEvent',
    'Event',
    'getComputedStyle',
    'requestAnimationFrame',
    'cancelAnimationFrame'
  ] as const
  const previous = new Map<string, PropertyDescriptor | undefined>()
  for (const [name, value] of [
    ...globals.map((name) => [name, window[name]] as const),
    ['window', window],
    ['IS_REACT_ACT_ENVIRONMENT', true]
  ] as const) {
    previous.set(name, Object.getOwnPropertyDescriptor(globalThis, name))
    Object.defineProperty(globalThis, name, { configurable: true, writable: true, value })
  }
  try {
    const React = await import('react')
    const { createRoot } = await import('react-dom/client')
    const { ProviderUsageIndicator } = await import('../src/components/status-bar/provider-usage-indicator')
    const { UsagePage } = await import('../src/components/usage/usage-page')
    const { TooltipProvider } = await import('../src/components/ui/tooltip')
    const { usageView } = await import('../src/screens/usage-limits-mapping')

    const start = 100_000
    const reset = start + 120_000
    let resetsAtMs = reset
    t.mock.timers.enable({ apis: ['Date', 'setTimeout'], now: start })
    const sampled: number[] = []
    const usage: React.ComponentProps<typeof ProviderUsageIndicator>['usage'] = (now) => {
      sampled.push(now)
      return usageView(
        [
          {
            provider: 'codex',
            providerInstance: 'work',
            windows: [
              {
                id: 'session',
                kind: 'session',
                scope: null,
                usedPercent: 99,
                resetsAtMs,
                windowDurationMins: 300
              }
            ],
            checkedAtMs: start,
            plan: null,
            unavailable: null,
            reading: false
          }
        ],
        [],
        now
      )
    }
    let watched = 0
    let refreshed = 0
    const root = createRoot(document.getElementById('root')!)
    try {
      await React.act(async () =>
        root.render(
          <TooltipProvider>
            <ProviderUsageIndicator
              usage={usage}
              onWatch={() => {
                watched++
                return () => {
                  watched--
                }
              }}
              onRefresh={() => {
                refreshed++
              }}
            />
          </TooltipProvider>
        )
      )
      const trigger = document.querySelector<HTMLButtonElement>('button[aria-label="Usage"]')!
      assert.match(trigger.className, /text-destructive/)
      await React.act(async () => t.mock.timers.tick(90_000))
      assert.deepEqual(sampled, [start])
      await React.act(async () => t.mock.timers.tick(30_000))
      assert.doesNotMatch(trigger.className, /text-destructive/)
      assert.deepEqual(sampled, [start, reset])
      await React.act(async () => t.mock.timers.tick(60_000))
      assert.deepEqual(sampled, [start, reset])

      resetsAtMs = Date.now() + 65_000
      await React.act(async () => trigger.click())
      assert.equal(watched, 1)
      assert.equal(refreshed, 1)
      assert.equal(sampled.at(-1), reset + 60_000)
      assert.match(document.querySelector('[role="dialog"]')?.textContent ?? '', /Updated 3m ago/)
      await React.act(async () => t.mock.timers.tick(60_000))
      assert.match(document.querySelector('[role="dialog"]')?.textContent ?? '', /Updated 4m ago/)
      const panel = document.querySelector('[role="dialog"]')!
      assert.match(panel.textContent!, /1% left.*Session.*Refills in 1m/)
      const details = panel.querySelector<HTMLButtonElement>('button[aria-expanded="false"]')!
      await React.act(async () => details.click())
      assert.match(panel.textContent!, /SessionRefills in.*1% left1m/)
      assert.equal(refreshed, 1, 'expanding the limits reuses the current reading')
      await React.act(async () => t.mock.timers.tick(5_000))
      assert.match(panel.textContent!, /Session.*100% left/)
      assert.doesNotMatch(panel.textContent!, /Refills in/)
      assert.doesNotMatch(trigger.className, /text-destructive/)
      assert.equal(refreshed, 1)

      resetsAtMs = Date.now() + 5_000
      await React.act(async () =>
        root.render(
          <TooltipProvider>
            <UsagePage
              limits={usage}
              history={{ period: 'past7Days', reading: false }}
              onPeriodChange={() => {}}
              onRefreshHistory={() => {}}
            />
          </TooltipProvider>
        )
      )
      const settings = document.querySelector('[data-slot="usage-page"]')!
      assert.match(settings.textContent!, /Session1%left.*Refills in1m/)
      await React.act(async () => t.mock.timers.tick(5_000))
      assert.match(settings.textContent!, /Session100%left/)
      assert.doesNotMatch(settings.textContent!, /Refills in/)
      const cost = [...settings.querySelectorAll('button')].find((button) => button.textContent === 'Cost')!
      await React.act(async () => cost.click())
      const count = sampled.length
      await React.act(async () => t.mock.timers.tick(60_000))
      assert.equal(sampled.length, count, 'hidden limits need no minute clock')
    } finally {
      await React.act(async () => root.unmount())
      assert.equal(watched, 0)
    }
  } finally {
    window.close()
    for (const [name, descriptor] of previous) {
      if (descriptor) Object.defineProperty(globalThis, name, descriptor)
      else Reflect.deleteProperty(globalThis, name)
    }
  }
})
