import { useCallback, useSyncExternalStore, type ReactNode } from 'react'
import type { SessionController } from '@/app/session-controller'
import { useWindowFrame } from '@/app/window-frame'
import type { FirstRunSource } from '@/app-source/first-run-source'
import { Onboarding, type OnboardingBasicsValue } from '@/components/onboarding/onboarding'
import { onboardingAgents } from './onboarding-mapping'
import { useAppearance } from './use-appearance'
import { useProviders } from './use-providers'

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

/** The first run on the real sources: provider checks, saved appearance and the editor setting. */
function OnboardingScreen({ controller }: { controller: SessionController }) {
  const providerSource = controller.source.providers
  const providers = useProviders(providerSource)
  const floating = useWindowFrame() === 'floating'
  const appearanceSource = controller.source.appearance
  const appearance = useAppearance(appearanceSource)
  const settingsSource = controller.source.settings
  const settings = useSyncExternalStore(
    useCallback((listener: () => void) => settingsSource?.subscribe(listener) ?? (() => {}), [settingsSource]),
    useCallback(() => settingsSource?.read(), [settingsSource])
  )
  const basics: OnboardingBasicsValue = {
    theme: appearance?.draft.mode ?? 'system',
    palette: appearance?.draft.colorTheme ?? 'neutral',
    editor: settings?.draft.editor ?? 'system'
  }
  const checkAgain = () => {
    for (const instance of providers?.instances ?? [])
      if (instance.canCheck) void providerSource?.recheck(instance.id, controller.commandId())
  }
  const changeBasics = (value: OnboardingBasicsValue) => {
    if (value.theme !== basics.theme || value.palette !== basics.palette)
      appearanceSource?.update({ mode: value.theme, colorTheme: value.palette })
    if (value.editor !== basics.editor) settingsSource?.update({ editor: value.editor })
  }
  return (
    <div className="h-dvh">
      <Onboarding
        floating={floating}
        agents={onboardingAgents(providers)}
        basics={basics}
        onCheckAgain={checkAgain}
        onBasicsChange={changeBasics}
        onFinish={() => controller.source.firstRun?.complete()}
      />
    </div>
  )
}
