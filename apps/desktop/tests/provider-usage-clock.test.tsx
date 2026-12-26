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

test('Usage wakes at reset across views and preserves pricing and provider colors', async (t) => {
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
    const refreshes: string[] = []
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
              onRefresh={(reason) => refreshes.push(reason)}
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
      assert.deepEqual(refreshes, ['open'])
      assert.equal(sampled.at(-1), reset + 60_000)
      assert.match(document.querySelector('[role="dialog"]')?.textContent ?? '', /Updated 3m ago/)
      await React.act(async () => t.mock.timers.tick(60_000))
      assert.match(document.querySelector('[role="dialog"]')?.textContent ?? '', /Updated 4m ago/)
      const panel = document.querySelector('[role="dialog"]')!
      assert.match(panel.textContent!, /1% left.*Session.*Refills in 1m/)
      const details = panel.querySelector<HTMLButtonElement>('button[aria-expanded="false"]')!
      await React.act(async () => details.click())
      assert.match(panel.textContent!, /SessionRefills in.*1% left1m/)
      assert.deepEqual(refreshes, ['open'], 'expanding the limits reuses the current reading')
      await React.act(async () => t.mock.timers.tick(5_000))
      assert.match(panel.textContent!, /Session.*100% left/)
      assert.doesNotMatch(panel.textContent!, /Refills in/)
      const refill = panel.querySelector('[title="Awaiting refresh"]')!
      assert.equal(refill.querySelector('[aria-hidden="true"]')?.textContent, '—')
      assert.equal(refill.querySelector('.sr-only')?.textContent, 'Awaiting refresh')
      assert.doesNotMatch(trigger.className, /text-destructive/)
      assert.deepEqual(refreshes, ['open'])

      await React.act(async () =>
        panel.querySelector<HTMLButtonElement>('button[aria-label="Refresh usage limits"]')!.click()
      )
      assert.deepEqual(refreshes, ['open', 'manual'])
      resetsAtMs = Date.now() + 5_000
      await React.act(async () =>
        root.render(
          <TooltipProvider>
            <UsagePage
              limits={usage}
              history={{ period: 'past7Days', reading: false }}
              onPeriodChange={() => {}}
              onRefreshHistory={() => {}}
              onRefreshLimits={(reason) => refreshes.push(reason)}
            />
          </TooltipProvider>
        )
      )
      const settings = document.querySelector('[data-slot="usage-page"]')!
      await React.act(async () =>
        settings.querySelector<HTMLButtonElement>('button[aria-label="Refresh usage limits"]')!.click()
      )
      assert.deepEqual(refreshes, ['open', 'manual', 'open', 'manual'])
      assert.match(settings.textContent!, /Session1%left.*Refills in1m/)
      await React.act(async () => t.mock.timers.tick(5_000))
      assert.match(settings.textContent!, /Session100%left/)
      assert.doesNotMatch(settings.textContent!, /Refills in/)
      assert.match(settings.textContent!, /100%Awaiting refresh/)
      const cost = [...settings.querySelectorAll('button')].find((button) => button.textContent === 'Cost')!
      await React.act(async () => cost.click())
      const count = sampled.length
      await React.act(async () => t.mock.timers.tick(60_000))
      assert.equal(sampled.length, count, 'hidden limits need no minute clock')

      const { sampleHistory } = await import('../src/components/usage/usage-samples')
      const { DashboardUsage } = await import('../src/components/dashboard/dashboard-usage')
      resetsAtMs = Date.now() + 5000
      await React.act(async () =>
        root.render(
          <DashboardUsage
            usage={usage}
            history={{ ...sampleHistory, costUsd: 0, unpricedTokens: sampleHistory.tokens.total }}
            retry={() => {}}
          />
        )
      )
      const dashboard = document.querySelector('section[aria-label="Usage"]')!
      assert.match(dashboard.textContent!, /1%/)
      assert.match(dashboard.textContent!, /Unpriced/)
      await React.act(async () => t.mock.timers.tick(5000))
      assert.match(dashboard.textContent!, /100%/)
      assert.ok(dashboard.querySelector('[title*="Awaiting refresh"][aria-label*="Awaiting refresh"]'))
      assert.match(dashboard.textContent!, /100% Awaiting refresh/)

      const { UsageGlance } = await import('../src/components/dashboard/usage-glance')
      const scopedUsage: React.ComponentProps<typeof UsageGlance>['usage'] = (now) =>
        usageView(
          [
            {
              provider: 'Claude',
              providerInstance: 'claude',
              windows: [
                {
                  id: 'five_hour',
                  kind: 'session',
                  scope: null,
                  usedPercent: 35,
                  resetsAtMs: now + 3_600_000,
                  windowDurationMins: 300
                },
                {
                  id: 'seven_day',
                  kind: 'weekly',
                  scope: null,
                  usedPercent: 20,
                  resetsAtMs: now + 86_400_000,
                  windowDurationMins: 10080
                },
                {
                  id: 'seven_day_sonnet',
                  kind: 'weekly',
                  scope: 'Sonnet',
                  usedPercent: 97,
                  resetsAtMs: now + 86_400_000,
                  windowDurationMins: 10080
                }
              ],
              checkedAtMs: now,
              plan: 'Max',
              unavailable: null,
              reading: false
            }
          ],
          [],
          now
        )
      await React.act(async () =>
        root.render(
          <TooltipProvider>
            <UsageGlance
              usage={scopedUsage}
              history={sampleHistory}
              folded={false}
              retry={() => {}}
              onFold={() => {}}
            />
          </TooltipProvider>
        )
      )
      const glance = document.querySelector('section[aria-label="Usage"]')!
      assert.match(glance.textContent!, /3%.*Sonnet · Weekly/)

      // Force the second series to rank first without changing chart order.
      const providers = sampleHistory.providers.map((entry, index) => ({ ...entry, costUsd: index + 1 }))
      await React.act(async () =>
        root.render(
          <TooltipProvider>
            <UsagePage
              defaultTab="cost"
              limits={usage}
              history={{ period: 'past7Days', reading: false, history: { ...sampleHistory, providers } }}
              onPeriodChange={() => {}}
              onRefreshHistory={() => {}}
            />
          </TooltipProvider>
        )
      )
      const dots = document.querySelectorAll('span[aria-hidden="true"][class*="bg-chart-"]')
      assert.match(dots[0]!.parentElement!.textContent!, /Claude/)
      const color = [...dots[0]!.classList].find((name) => name.includes('bg-chart-'))!
      const modelBar = document.querySelector('[data-model="claude-opus-5-5"] [class*="bg-chart-"]')!
      assert.ok(modelBar.classList.contains(color))
      const strokes = document.querySelectorAll('path[class*="stroke-chart-"]')
      assert.ok(strokes[1]!.classList.contains(color.replace('bg-', 'stroke-')))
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
