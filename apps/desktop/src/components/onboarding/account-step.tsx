import { Enroll } from '@/components/remote/enroll'
import { Problem, Recovery } from '@/components/remote/remote-settings'
import { AddDevice, NameComputer } from '@/components/remote/remote-setup'
import { deviceIcon, type RemoteView } from '@/components/remote/remote-view'
import { Button } from '@/components/ui/button'
import { CheckCircleIcon } from '@/components/ui/icons'
import { PendingIcon } from '@/components/ui/pending-icon'
import type { OnboardingStep } from './onboarding-view'
import { StepPage } from './step-page'

/** What the step asks for now; the recovery code comes first, as it is shown once. */
function heading(view: RemoteView): [title: string, description: string] {
  if (view.recovery) return ['Your account is ready', 'Keep your recovery code somewhere safe.']
  if (view.stage === 'name') return ['Name this computer', 'Your other devices will show it by this name.']
  if (view.stage === 'add' && !view.computer.allowed)
    return ['Remote access is off', 'You can allow connections later in Settings → Remote access.']
  if (view.stage === 'add')
    return ['Add your phone', 'Follow your sessions from anywhere. You can also add devices later.']
  if (view.stage === 'ready') return ['Your account is connected', 'Manage your devices in Settings → Remote access.']
  return [
    'Use your sessions anywhere',
    'Create an account to connect from your phone or another computer. You can skip this and work locally.'
  ]
}

/** The account that connects the user's devices, set up here or skipped for later. */
export function AccountStep({
  view,
  steps,
  onBack,
  onContinue
}: {
  view: RemoteView
  steps: OnboardingStep[]
  onBack: () => void
  onContinue: () => void
}) {
  const [title, description] = heading(view)
  const { stage, recovery } = view
  const connected = !recovery && (stage === 'add' || stage === 'ready')
  const Device = deviceIcon(view.computer.kind)
  return (
    <StepPage
      step="account"
      steps={steps}
      title={title}
      description={description}
      actions={
        <>
          <Button variant="ghost" disabled={!!recovery || view.busy} onClick={onBack}>
            Back
          </Button>
          <Button
            variant={connected ? 'default' : 'secondary'}
            // The code is shown once, and a sign-in that is under way still has to answer.
            disabled={!!recovery || (!connected && view.busy)}
            onClick={() => {
              if (stage === 'add') view.advance()
              onContinue()
            }}
          >
            {connected ? 'Continue' : 'Skip for now'}
          </Button>
        </>
      }
    >
      <Problem view={view} />
      {recovery ? (
        <Recovery view={view} />
      ) : stage === 'loading' ? (
        <p role="status" className="flex items-center gap-2 text-row text-muted-foreground">
          <PendingIcon />
          Checking this computer…
        </p>
      ) : (
        <div className="surface-card p-4">
          {stage === 'signIn' ? (
            <Enroll view={view.enrollment} server={view.server} name={view.suggestedName} initialRegister />
          ) : stage === 'name' ? (
            <NameComputer view={view} />
          ) : stage === 'add' && view.computer.allowed ? (
            <AddDevice server={view.server} />
          ) : (
            <p className="flex items-center gap-2 text-row text-foreground">
              <Device className="size-4 shrink-0 text-muted-foreground" />
              <bdi className="min-w-0 truncate">{view.computer.name}</bdi>
              <span className="ml-auto flex min-w-0 items-center gap-1.5 text-xs text-muted-foreground">
                <CheckCircleIcon className="size-3.5 shrink-0 text-status-success" />
                <bdi className="truncate">{view.username ? `Signed in as ${view.username}` : 'Signed in'}</bdi>
              </span>
            </p>
          )}
        </div>
      )}
    </StepPage>
  )
}
