import { useState, type ReactNode } from 'react'
import { QRCodeSVG } from 'qrcode.react'
import { SettingsGroup } from '@/components/settings/settings-rows'
import { Button } from '@/components/ui/button'
import { CheckLgIcon } from '@/components/ui/icons'
import { Input } from '@/components/ui/input'
import { Switch } from '@/components/ui/switch'
import { cn } from '@/lib/class-names'
import { Enroll } from './enroll'
import { deviceIcon, type RemoteView } from './remote-view'

function Step({
  number,
  title,
  state,
  summary,
  children
}: {
  number: number
  title: string
  state: 'done' | 'current' | 'next'
  summary?: string
  children?: ReactNode
}) {
  return (
    <li aria-current={state === 'current' ? 'step' : undefined} className="flex gap-3 px-4 py-3">
      <span
        aria-hidden
        className={cn(
          'flex size-6 shrink-0 items-center justify-center rounded-full text-xs',
          state === 'current' ? 'bg-primary text-primary-foreground' : 'bg-background text-muted-foreground'
        )}
      >
        {state === 'done' ? <CheckLgIcon className="size-3.5" /> : number}
      </span>
      <div className="flex min-w-0 grow flex-col gap-3 pt-0.5">
        <div className="flex flex-wrap items-center gap-x-3">
          <span
            className={cn('grow text-row', state === 'next' ? 'text-muted-foreground' : 'font-medium text-foreground')}
          >
            {title}
            {state === 'done' && <span className="sr-only">, done</span>}
          </span>
          {summary && <bdi className="min-w-0 truncate text-xs text-muted-foreground">{summary}</bdi>}
        </div>
        {state === 'current' && children}
      </div>
    </li>
  )
}

/** The server's own page is the phone app: the code carries nothing private. */
export function AddDevice({ server }: { server: string }) {
  return (
    <div className="flex flex-wrap items-center gap-4">
      <QRCodeSVG value={server} size={136} marginSize={3} title="Opens the sign-in page on your phone" />
      <div className="flex min-w-0 basis-48 grow flex-col gap-2 text-row">
        <p>Scan with your phone’s camera and sign in. Then choose this computer there and approve it here.</p>
        <p className="text-xs text-muted-foreground">
          On another computer, open Settings → Remote access in ByteBite Code and sign in with the same account.
        </p>
        <p className="text-xs text-muted-foreground select-text wrap-anywhere">{server}</p>
      </div>
    </div>
  )
}

export function NameComputer({ view }: { view: RemoteView }) {
  const { computer } = view
  const [allow, setAllow] = useState(true)
  return (
    <form
      className="flex flex-col gap-4"
      onSubmit={(event) => {
        event.preventDefault()
        const name = String(new FormData(event.currentTarget).get('name') ?? '').trim()
        if (!name) return
        if (name !== computer.name) computer.rename(name)
        if (allow !== computer.allowed) computer.allow(allow)
        view.advance('add')
      }}
    >
      <Input
        name="name"
        aria-label="Computer name"
        defaultValue={computer.name}
        maxLength={64}
        required
        autoFocus
        autoComplete="off"
      />
      <label className="flex items-center gap-4">
        <span className="flex min-w-0 grow flex-col gap-0.5">
          <span className="text-row">Allow connections to this computer</span>
          <span className="text-xs text-muted-foreground">
            You approve each device once. ByteBite Code must stay open.
          </span>
        </span>
        <Switch aria-label="Allow connections to this computer" checked={allow} onCheckedChange={setAllow} />
      </label>
      <Button type="submit" size="sm" className="self-start" disabled={view.busy}>
        Continue
      </Button>
    </form>
  )
}

export function RemoteSetup({ view }: { view: RemoteView }) {
  const { stage, computer } = view
  return (
    <SettingsGroup
      title="Set up remote access"
      description="Open this computer’s sessions from your phone or another computer. Local work never needs an account."
    >
      <ol>
        <Step
          number={1}
          title="Sign in"
          state={stage === 'signIn' ? 'current' : 'done'}
          summary={stage === 'signIn' ? undefined : view.username}
        >
          <Enroll view={view.enrollment} server={view.server} name={view.suggestedName} />
        </Step>
        <Step
          number={2}
          title="Name this computer"
          state={stage === 'name' ? 'current' : stage === 'add' ? 'done' : 'next'}
          summary={
            stage === 'add'
              ? `${computer.name} · ${computer.allowed ? 'Connections allowed' : 'Connections off'}`
              : undefined
          }
        >
          <NameComputer view={view} />
        </Step>
        <Step number={3} title="Add your phone or another computer" state={stage === 'add' ? 'current' : 'next'}>
          <AddDevice server={view.server} />
          {!computer.allowed && (
            <div className="flex flex-wrap items-center gap-2">
              <p className="text-xs text-status-warning-text">
                Your devices can’t open this computer until you allow connections.
              </p>
              <Button size="xs" variant="outline" disabled={computer.allowBusy} onClick={() => computer.allow(true)}>
                Allow connections
              </Button>
            </div>
          )}
          {view.devices.length > 0 && (
            <ul aria-label="Added devices" className="flex flex-col gap-1 text-row">
              {view.devices.map((device) => {
                const Icon = deviceIcon(device.kind)
                return (
                  <li key={device.id} className="flex items-center gap-2">
                    <Icon className="size-4 text-muted-foreground" />
                    <bdi className="truncate">{device.name}</bdi>
                    <span className="text-xs text-muted-foreground">{device.status}</span>
                  </li>
                )
              })}
            </ul>
          )}
          <Button
            size="sm"
            variant={view.devices.length ? 'default' : 'outline'}
            className="self-start"
            onClick={() => view.advance()}
          >
            {view.devices.length ? 'Done' : 'Do this later'}
          </Button>
        </Step>
      </ol>
    </SettingsGroup>
  )
}
