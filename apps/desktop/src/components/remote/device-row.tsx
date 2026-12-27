import { sessionManagementDescription } from './remote-view'
import { useRef, useState, type ReactNode } from 'react'
import { Button } from '@/components/ui/button'
import { Checkbox } from '@/components/ui/checkbox'
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuSeparator,
  DropdownMenuTrigger
} from '@/components/ui/dropdown-menu'
import { DotsHorizontalIcon } from '@/components/ui/icons'
import { Input } from '@/components/ui/input'
import { cn } from '@/lib/class-names'
import { ComparisonDigits } from './comparison-digits'
import { PermissionChoice, permissionSummary } from './permission-choice'
import {
  deviceIcon,
  permissions,
  usualPermissions,
  type DeviceKind,
  type DeviceView,
  type Permission
} from './remote-view'
import { countdown, useSecondsLeft } from './use-seconds-left'

export function DeviceIdentity({
  name,
  kind,
  online,
  status,
  detail,
  children
}: {
  name: string
  kind?: DeviceKind
  online: boolean
  status: string
  /** What the row asks or shows under the device, at the width of the row. */
  detail?: ReactNode
  children?: ReactNode
}) {
  const Icon = deviceIcon(kind)
  return (
    <div role="group" aria-label={name} className="flex flex-col gap-3 px-4 py-3">
      <div className="flex flex-wrap items-center gap-x-3 gap-y-2">
        <Icon className="size-5 shrink-0 text-muted-foreground" />
        <div className="flex min-w-0 basis-36 grow flex-col gap-0.5">
          <bdi title={name} className="truncate text-row text-foreground">
            {name}
          </bdi>
          <span className="flex items-baseline gap-1.5 text-xs text-muted-foreground">
            <span
              aria-hidden
              className={cn(
                'size-1.5 shrink-0 -translate-y-px rounded-full',
                online ? 'bg-status-success' : 'bg-muted-foreground/50'
              )}
            />
            {status}
          </span>
        </div>
        {children && <div className="ml-auto flex shrink-0 items-center gap-2">{children}</div>}
      </div>
      {detail}
    </div>
  )
}

export function DeviceName({
  name,
  busy,
  onSave,
  onCancel
}: {
  name: string
  busy: boolean
  onSave(name: string): void
  onCancel?(): void
}) {
  return (
    <form
      className="flex flex-wrap items-center gap-2"
      onSubmit={(event) => {
        event.preventDefault()
        const next = String(new FormData(event.currentTarget).get('name') ?? '').trim()
        if (next) onSave(next)
      }}
    >
      <Input
        name="name"
        aria-label="Device name"
        className="min-w-0 basis-44 grow"
        defaultValue={name}
        maxLength={64}
        required
        autoFocus
        autoComplete="off"
        onFocus={(event) => event.currentTarget.select()}
      />
      <Button type="submit" size="sm" disabled={busy}>
        Save
      </Button>
      {onCancel && (
        <Button size="sm" variant="ghost" onClick={onCancel}>
          Cancel
        </Button>
      )}
    </form>
  )
}

function Waiting({ name, waiting }: { name: string; waiting: NonNullable<DeviceView['waiting']> }) {
  const seconds = useSecondsLeft(waiting.expires)
  return (
    <div className="flex flex-col gap-3">
      <p className="text-row">
        Approve on <bdi>{name}</bdi>. Check that it shows the same number.
      </p>
      <ComparisonDigits digits={waiting.digits} className="rounded-md bg-background" />
      <div className="flex items-center gap-2">
        <span className="mr-auto text-xs text-muted-foreground">
          <span role="status">Waiting for approval</span> · {countdown(seconds)}
        </span>
        <Button size="sm" variant="ghost" onClick={waiting.cancel}>
          Stop waiting
        </Button>
      </div>
    </div>
  )
}

function Confirm({
  children,
  action,
  busy,
  onConfirm,
  onCancel
}: {
  children: ReactNode
  action: string
  busy: boolean
  onConfirm(): void
  onCancel(): void
}) {
  return (
    <div className="flex flex-wrap items-center gap-2">
      <p className="min-w-0 basis-52 grow text-xs text-muted-foreground">{children}</p>
      <Button size="sm" variant="ghost" onClick={onCancel}>
        Cancel
      </Button>
      <Button size="sm" variant="destructive" disabled={busy} onClick={onConfirm}>
        {action}
      </Button>
    </div>
  )
}

type Panel = 'rename' | 'access' | 'manage' | 'stop' | 'remove'

export function DeviceRow({ device, busy }: { device: DeviceView; busy: boolean }) {
  const [panel, setPanel] = useState<Panel>()
  const [rights, setRights] = useState<Permission[]>(usualPermissions)
  const [consent, setConsent] = useState(false)
  const { connect, open, waiting, allowed, manage, stopAccess, rename } = device
  const menu = useRef<HTMLButtonElement>(null)
  const detailBox = useRef<HTMLDivElement>(null)
  const opening = useRef(false)
  const close = () => {
    setPanel(undefined)
    menu.current?.focus()
  }
  const show = (next: Panel) => {
    opening.current = true
    if (next === 'access') setRights(device.granted ?? usualPermissions)
    if (next === 'manage') setConsent(device.manage?.granted ?? false)
    setPanel(next)
  }
  const detail = waiting ? (
    <Waiting name={device.name} waiting={waiting} />
  ) : panel === 'rename' && rename ? (
    <DeviceName
      name={device.name}
      busy={busy}
      onCancel={close}
      onSave={(name) => {
        close()
        rename(name)
      }}
    />
  ) : panel === 'access' && connect ? (
    <div className="flex flex-col gap-3">
      <PermissionChoice
        offered={Object.keys(permissions) as Permission[]}
        chosen={rights}
        disabled={busy}
        onChange={setRights}
      />
      <p className="text-xs text-muted-foreground">
        You approve this on <bdi>{device.name}</bdi>.
      </p>
      <div className="flex gap-2">
        <Button
          size="sm"
          disabled={busy}
          onClick={() => {
            close()
            connect(rights)
          }}
        >
          Ask for access
        </Button>
        <Button size="sm" variant="ghost" onClick={close}>
          Cancel
        </Button>
      </div>
    </div>
  ) : panel === 'manage' && manage ? (
    <div className="flex flex-col gap-3">
      <label className="flex items-start gap-2 text-row">
        <Checkbox
          className="mt-0.5"
          checked={consent}
          disabled={busy || (!consent && !manage.canGrant)}
          onCheckedChange={(checked) => setConsent(checked === true)}
        />
        <span className="flex flex-col gap-0.5">
          <span>
            Allow <bdi>{device.name}</bdi> to manage sessions on <bdi>{manage.hostName}</bdi>
          </span>
          <span className="text-xs text-muted-foreground">{sessionManagementDescription}</span>
        </span>
      </label>
      <div className="flex gap-2">
        <Button
          size="sm"
          disabled={busy || (consent && !manage.canGrant) || consent === manage.granted}
          onClick={() => {
            close()
            manage.change(consent)
          }}
        >
          Save
        </Button>
        <Button size="sm" variant="ghost" onClick={close}>
          Cancel
        </Button>
      </div>
    </div>
  ) : panel === 'remove' ? (
    <Confirm
      action="Remove device"
      busy={busy}
      onCancel={close}
      onConfirm={() => {
        close()
        device.remove()
      }}
    >
      <bdi>{device.name}</bdi> is signed out everywhere. To come back it has to sign in and be approved again.
    </Confirm>
  ) : panel === 'stop' && stopAccess ? (
    <Confirm
      action="Stop access"
      busy={busy}
      onCancel={close}
      onConfirm={() => {
        close()
        stopAccess()
      }}
    >
      <bdi>{device.name}</bdi> disconnects now. You have to approve it again before it can use this computer.
    </Confirm>
  ) : undefined

  return (
    <DeviceIdentity
      name={device.name}
      kind={device.kind}
      online={device.online}
      status={
        allowed
          ? `${device.status} · Can use this computer (${permissionSummary(allowed).toLowerCase()})${
              manage?.granted ? ' · Manages sessions' : ''
            }`
          : device.status
      }
      detail={
        detail && (
          <div
            ref={detailBox}
            data-slot={panel && 'device-panel'}
            onKeyDown={(event) => {
              if (event.key !== 'Escape' || !panel) return
              // Only this panel closes, not the dialog around it.
              event.stopPropagation()
              event.nativeEvent.stopImmediatePropagation()
              close()
            }}
          >
            {detail}
          </div>
        )
      }
    >
      {open ? (
        <Button size="sm" variant="outline" aria-label={`Open ${device.name}`} disabled={busy} onClick={open}>
          Open
        </Button>
      ) : (
        connect &&
        !waiting &&
        panel !== 'access' && (
          <Button
            size="sm"
            aria-label={`Connect to ${device.name}`}
            disabled={busy}
            onClick={() => connect(usualPermissions)}
          >
            Connect
          </Button>
        )
      )}
      <DropdownMenu>
        <DropdownMenuTrigger asChild>
          <Button ref={menu} size="icon-sm" variant="ghost" aria-label={`More for ${device.name}`}>
            <DotsHorizontalIcon />
          </Button>
        </DropdownMenuTrigger>
        <DropdownMenuContent
          align="end"
          onCloseAutoFocus={(event) => {
            // The menu held the focus until now, so the panel an item opened gets it here.
            if (!opening.current) return
            opening.current = false
            event.preventDefault()
            detailBox.current?.querySelector<HTMLElement>('input, button')?.focus()
          }}
        >
          {rename && <DropdownMenuItem onSelect={() => show('rename')}>Rename</DropdownMenuItem>}
          {connect && (
            <DropdownMenuItem onSelect={() => show('access')}>
              {open ? 'Change access…' : 'Choose access…'}
            </DropdownMenuItem>
          )}
          {manage && (
            <DropdownMenuItem onSelect={() => show('manage')}>
              {manage.granted ? 'Stop managing sessions…' : 'Allow managing sessions…'}
            </DropdownMenuItem>
          )}
          {stopAccess && (
            <DropdownMenuItem onSelect={() => show('stop')}>Stop its access to this computer…</DropdownMenuItem>
          )}
          {(rename || connect || manage || stopAccess) && <DropdownMenuSeparator />}
          <DropdownMenuItem variant="destructive" onSelect={() => show('remove')}>
            Remove device…
          </DropdownMenuItem>
        </DropdownMenuContent>
      </DropdownMenu>
    </DeviceIdentity>
  )
}
