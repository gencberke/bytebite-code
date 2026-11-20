/**
 * GEN-62 startup: launch to a usable window on generated stores of a known
 * size (the base store, 10x history per Session, 10x Sessions) and, apart, a
 * start that migrates an older-schema store.
 */
import { MeasuredApp, hostEvents, worstLockMetrics, slowestLockSites } from './measurement-app.mjs'
import { prepareMigration } from './paged-history.mjs'

export const STARTUP_VARIANTS = ['base', 'history10x', 'sessions10x', 'migrating']

// Runs in the page right after the WebDriver session exists. Usable: the engine
// is ready and, for a store with Sessions, the sidebar lists them.
function usableProbe(expectRows, done) {
  const usable = () =>
    !!document.querySelector('[data-engine-ready="true"]') &&
    (!expectRows || !!document.querySelector('[data-session-row-id]'))
  const finish = (fields) =>
    done({
      ...fields,
      timeOrigin: performance.timeOrigin,
      paint: performance.getEntriesByType('paint').map((entry) => ({
        name: entry.name,
        at: performance.timeOrigin + entry.startTime
      })),
      readyState: document.readyState
    })
  if (usable()) return finish({ usableAt: Date.now(), alreadyUsable: true })
  const observer = new MutationObserver(() => {
    if (!usable()) return
    observer.disconnect()
    finish({ usableAt: Date.now(), alreadyUsable: false })
  })
  observer.observe(document.documentElement, { subtree: true, childList: true, attributes: true })
  setTimeout(() => {
    observer.disconnect()
    finish({ usableAt: null, alreadyUsable: false })
  }, 30000)
}

export async function startup({ service, binary, root, fixtures, index }) {
  const metrics = {}
  const raw = {}
  const apps = []
  for (const variant of STARTUP_VARIANTS) {
    const app = new MeasuredApp({
      service,
      binary,
      root,
      id: `startup-${variant}-${index}`,
      workspace: await fixtures.workspace()
    })
    apps.push(app)
    if (variant === 'migrating') await prepareMigration(app)
    else await app.useStore((await fixtures.store(variant)).directory)
    app.onSession = (browser) => browser.executeAsync(usableProbe, variant !== 'migrating')
    await app.measure(async () => {})
    const events = hostEvents(app.events)
    const host = events.first('startup.hostStarted')
    const store = events.first('startup.storeOpened')
    const ready = events.first('startup.engineReady')
    const look = app.firstLook
    const key = (name) => `startup.${variant}.${name}`
    const usableAt = look?.usableAt ?? null
    const set = (name, value) => {
      if (Number.isFinite(value)) metrics[key(name)] = value
    }
    // The embedded WebDriver attaches about 1.5 s after launch, usually after the
    // window is already usable, so its first look is only an upper bound. The
    // estimate is the first paint once the renderer has its snapshot (its first
    // command, the startup Session selection, follows the snapshot).
    const firstCommand = events.first('command.received', {}, host?.at ?? 0)
    const paint = look?.paint?.find((entry) => entry.name === 'first-contentful-paint') ?? look?.paint?.[0]
    const estimate =
      look?.alreadyUsable && paint && firstCommand ? Math.max(paint.at, firstCommand.at) : (usableAt ?? NaN)
    set('launchToUsableMs', estimate - app.launchAt)
    set('launchToUsableUpperBoundMs', usableAt - app.launchAt)
    set('launchToRendererFirstCommandMs', firstCommand?.at - app.launchAt)
    set('launchToHostStartedMs', host?.at - app.launchAt)
    set('hostStartedToStoreOpenStartMs', store?.at - store?.detail?.ms - host?.at)
    set('storeOpenMs', store?.detail?.ms)
    set('storeOpenedToEngineReadyMs', ready?.at - store?.at)
    set('engineReadyToUsableMs', estimate - ready?.at)
    set('launchToFirstPaintMs', paint?.at - app.launchAt)
    raw[variant] = {
      launchAt: app.launchAt,
      sessionAt: app.sessionAt,
      page: look,
      // True when the window was already usable at the first WebDriver look; the
      // usable time is then the first-paint estimate, the look its upper bound.
      usableAtFirstLook: look?.alreadyUsable ?? null,
      usableBasis:
        look?.alreadyUsable && paint && firstCommand
          ? 'first paint after the renderer first command'
          : 'first WebDriver observation',
      storeOpened: store?.detail,
      engineReady: ready?.detail,
      events: app.events.filter((event) => event.event.startsWith('startup.')),
      slowestLockSites: slowestLockSites(app.aggregates)
    }
  }
  return { metrics: { ...metrics, ...worstLockMetrics(apps) }, raw }
}
