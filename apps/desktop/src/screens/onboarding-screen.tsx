import { useCallback, useSyncExternalStore, type ReactNode } from 'react'
import type { SessionController } from '@/app/session-controller'
import type { FirstRunSource } from '@/app-source/first-run-source'
import { deferredScreen } from './deferred-screen'

// The first run shows once per install; its code waits in its own chunk.
const { Deferred: OnboardingScreen } = deferredScreen(() =>
  import('./onboarding-first-run').then((module) => module.OnboardingScreen)
)

function useFirstRun(source: FirstRunSource | undefined) {
  const subscribe = useCallback((listener: () => void) => source?.subscribe(listener) ?? (() => {}), [source])
  const read = useCallback(() => source?.read(), [source])
  return useSyncExternalStore(subscribe, read)
}

/**
 * Shows the first run until it is finished once, then the app. A source without a first run, or a
 * store that has not answered yet, opens the app.
 */
export function FirstRunGate({ controller, children }: { controller: SessionController; children: ReactNode }) {
  const completed = useFirstRun(controller.source.firstRun)
  return completed === false ? <OnboardingScreen controller={controller} /> : children
}
