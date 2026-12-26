import { useCallback, useSyncExternalStore, type ComponentProps } from 'react'
import type { SessionController } from '@/app/session-controller'
import type { RemoteDevices } from '@/app-source/remote-source'
import { AccountStep } from '@/components/onboarding/account-step'
import { Onboarding, type OnboardingBasicsValue } from '@/components/onboarding/onboarding'
import type { CommandReceipt } from '@/generated/contracts'
import {
  providerAddFailed,
  providerInstallFailed,
  providerRemoveFailed,
  providerSignInFailed
} from '@/components/settings/provider-management-wording'
import { onboardingAgents, onboardingRemovedAgents } from './onboarding-mapping'
import { IncomingRequests, useRemoteView } from './remote-access'
import { useAppearance } from './use-appearance'
import { useProviders } from './use-providers'

/** The engine's refusal of an agent action, or nothing once it was accepted. */
async function refusal(receipt: Promise<CommandReceipt> | undefined, fallback: string) {
  const answer = await receipt
  return answer?.accepted ? undefined : (answer?.error ?? fallback)
}

function Account({ remote, ...step }: { remote: RemoteDevices } & Omit<ComponentProps<typeof AccountStep>, 'view'>) {
  return <AccountStep view={useRemoteView(remote)} {...step} />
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
  const remote = controller.platform.remote
  const checkAgain = () => {
    for (const instance of providers?.instances ?? [])
      if (
        instance.canCheck &&
        !instance.signIn?.running &&
        !instance.install?.running &&
        instance.status !== 'checking'
      )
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
        agents={onboardingAgents(providers, !!providerSource?.install)}
        removedAgents={onboardingRemovedAgents(providers)}
        agentActions={{
          onInstall: (id) => refusal(providerSource?.install?.(id, controller.commandId()), providerInstallFailed),
          onCancelInstall: (id) => void providerSource?.cancelInstall?.(id, controller.commandId()),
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
        renderAccount={remote && ((step) => <Account remote={remote} {...step} />)}
        basics={basics}
        onCheckAgain={checkAgain}
        onBasicsChange={changeBasics}
        onFinish={() => controller.source.firstRun?.complete()}
      />
      {remote && <IncomingRequests source={remote.incoming} />}
    </div>
  )
}
