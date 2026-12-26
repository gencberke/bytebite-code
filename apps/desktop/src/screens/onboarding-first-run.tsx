import { useCallback, useSyncExternalStore } from 'react'
import type { SessionController } from '@/app/session-controller'
import { Onboarding, type OnboardingBasicsValue } from '@/components/onboarding/onboarding'
import type { CommandReceipt } from '@/generated/contracts'
import {
  providerAddFailed,
  providerRemoveFailed,
  providerSignInFailed
} from '@/components/settings/provider-management-wording'
import { onboardingAgents, onboardingRemovedAgents } from './onboarding-mapping'
import { useAppearance } from './use-appearance'
import { useProviders } from './use-providers'

/** The engine's refusal of an agent action, or nothing once it was accepted. */
async function refusal(receipt: Promise<CommandReceipt> | undefined, fallback: string) {
  const answer = await receipt
  return answer?.accepted ? undefined : (answer?.error ?? fallback)
}

/** The first run on the real sources: provider checks, saved appearance and the editor setting. */
export function OnboardingScreen({ controller }: { controller: SessionController }) {
  const providerSource = controller.source.providers
  const providers = useProviders(providerSource)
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
      if (instance.canCheck && !instance.signIn?.running && instance.status !== 'checking')
        void providerSource?.recheck(instance.id, controller.commandId())
  }
  const changeBasics = (value: OnboardingBasicsValue) => {
    if (value.theme !== basics.theme || value.palette !== basics.palette)
      appearanceSource?.update({ mode: value.theme, colorTheme: value.palette })
    if (value.editor !== basics.editor) settingsSource?.update({ editor: value.editor })
  }
  return (
    <div className="h-dvh">
      <Onboarding
        agents={onboardingAgents(providers)}
        removedAgents={onboardingRemovedAgents(providers)}
        agentActions={{
          onSignIn: (id) => refusal(providerSource?.signIn?.(id, null, controller.commandId()), providerSignInFailed),
          onCancelSignIn: (id) => void providerSource?.cancelSignIn?.(id, controller.commandId()),
          onRemove: (id) =>
            refusal(
              providerSource?.remove?.(
                id,
                controller.commandId(),
                providers?.instances.find((instance) => instance.id === id)?.profile
              ),
              providerRemoveFailed
            ),
          onAdd: (id) => refusal(providerSource?.restore?.(id, controller.commandId()), providerAddFailed)
        }}
        basics={basics}
        onCheckAgain={checkAgain}
        onBasicsChange={changeBasics}
        onFinish={() => controller.source.firstRun?.complete()}
      />
    </div>
  )
}
