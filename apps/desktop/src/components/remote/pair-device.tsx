import { useEffect, useState } from 'react'
import { QRCodeSVG } from 'qrcode.react'
import { Button } from '@/components/ui/button'
import { Checkbox } from '@/components/ui/checkbox'
import { SettingsGroup, SettingsNote, SettingsRow } from '@/components/settings/settings-rows'
import { permissions, type Pairing, type HostView } from './remote-view'

function useSecondsLeft(expires: number) {
  const [now, setNow] = useState(Date.now)
  useEffect(() => {
    const timer = setInterval(() => {
      const current = Date.now()
      setNow(current)
      if (current >= expires) clearInterval(timer)
    }, 1000)
    return () => clearInterval(timer)
  }, [expires])
  return Math.max(0, Math.ceil((expires - now) / 1000))
}

export function Invitation({
  invitation,
  origin
}: {
  invitation: NonNullable<HostView['invitation']>
  origin: string
}) {
  const seconds = useSecondsLeft(invitation.expires)
  if (!seconds) return <SettingsNote>Code expired. Create a new code to pair.</SettingsNote>
  return (
    <div className="flex flex-wrap items-center gap-4 px-4 py-3">
      <QRCodeSVG value={invitation.url} size={160} marginSize={4} title="Scan to pair this computer" />
      <div className="flex min-w-0 basis-48 grow flex-col gap-2 text-xs text-muted-foreground">
        <p>
          Scan on your device, or sign in with the same account at{' '}
          <span className="select-text wrap-anywhere text-foreground">{origin}</span> and enter this code.
        </p>
        <code aria-label="Pairing code" className="select-all text-title text-foreground wrap-anywhere">
          {invitation.code}
        </code>
        <p>One use · Expires in {seconds}s. Keep this code private.</p>
      </div>
    </div>
  )
}

export function PairDevice({ request, busy }: { request: Pairing; busy: boolean }) {
  const [chosen, setChosen] = useState(request.requested)
  const [matches, setMatches] = useState(false)
  const seconds = useSecondsLeft(request.expires)
  if (!seconds)
    return (
      <SettingsGroup title="Pairing request">
        <SettingsNote>Request expired.</SettingsNote>
      </SettingsGroup>
    )
  const highImpact = chosen.some((permission) => permission !== 'read' && permission !== 'fileRead')
  return (
    <SettingsGroup
      title="Pairing request"
      description="Approve only your own device. Deny unexpected requests or mismatched digits."
    >
      <SettingsRow label={<bdi>{request.label}</bdi>} description={<span className="select-text">{request.key}</span>}>
        <code className="text-title tabular-nums">{request.digits}</code>
      </SettingsRow>
      <div className="flex flex-col gap-3 px-4 py-3 text-row">
        {request.requested.map((right) => (
          <label key={right} className="flex items-center gap-2">
            <Checkbox
              checked={chosen.includes(right)}
              disabled={busy || right === 'read' || (right === 'import' && !chosen.includes('operate'))}
              onCheckedChange={(checked) =>
                setChosen((current) =>
                  checked
                    ? [...current, right]
                    : current.filter((item) => item !== right && !(right === 'operate' && item === 'import'))
                )
              }
            />
            {permissions[right]}
            {right === 'read' && ' (required)'}
          </label>
        ))}
        <p className="text-xs text-muted-foreground">Messages, command output and changes may contain secrets.</p>
        {highImpact && (
          <p className="text-xs text-status-warning-text">
            Agent commands, approvals, file writes and terminal access can run code as your OS user. A shell can access
            files outside the workspace.
          </p>
        )}
        <label className="flex items-center gap-2">
          <Checkbox checked={matches} disabled={busy} onCheckedChange={(value) => setMatches(value === true)} />
          The same eight digits appear on my device
        </label>
        <div className="flex flex-wrap items-center gap-2">
          <span className="mr-auto text-xs text-muted-foreground">Expires in {seconds}s</span>
          <Button size="sm" variant="outline" disabled={busy} onClick={() => request.decide(false, [])}>
            Deny
          </Button>
          <Button
            size="sm"
            disabled={busy || !matches || !chosen.includes('read')}
            onClick={() => request.decide(true, chosen)}
          >
            Approve pairing
          </Button>
        </div>
      </div>
    </SettingsGroup>
  )
}
