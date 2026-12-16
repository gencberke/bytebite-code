import { LockIcon } from '@/components/ui/icons'
import type { ProviderInstanceView } from '@/components/new-session/new-session-view'
import { ProviderMark } from '@/components/session-list/provider-mark'
import { IconButton } from '@/components/ui/icon-button'
import { cn } from '@/lib/class-names'

/** The harnesses the model picker offers beside its models (GEN-192). */
export type HarnessChoice = {
  instances: ProviderInstanceView[]
  instanceId: string
  /** Absent once a session has started: it keeps its harness (D-6). */
  onChange?: (id: string) => void
}

/** An instance's name tells instances of one provider apart; a provider with one instance is named alone. */
export function harnessLabel(instance: ProviderInstanceView, instances: ProviderInstanceView[]) {
  return instance.name &&
    instances.some((other) => other !== instance && other.provider.name === instance.provider.name)
    ? `${instance.provider.name} · ${instance.name}`
    : instance.provider.name
}

type HarnessRailProps = HarnessChoice & {
  /** Preview an unavailable harness or return to the selected one. */
  onShowUnavailable: (id: string | undefined) => void
}

/**
 * A narrow strip of harness marks on the model picker's left (GEN-192, option B). Choosing one
 * shows its models beside it; the list's heading and each mark's tooltip name the harness. An
 * unavailable harness stays reachable, so choosing it can show why it cannot start. A started
 * session shows only its own mark, which does nothing.
 */
export function HarnessRail({ instances, instanceId, onChange, onShowUnavailable }: HarnessRailProps) {
  if (!onChange) {
    const own = instances.find((instance) => instance.id === instanceId)
    const label = own && harnessLabel(own, instances)
    return (
      <div className="flex w-11 shrink-0 flex-col items-center bg-inset py-1">
        {own && label ? (
          <span
            role="img"
            aria-label={label}
            className="flex size-control-sm items-center justify-center rounded-md bg-accent text-foreground"
          >
            <ProviderMark provider={{ ...own.provider, name: label }} />
          </span>
        ) : null}
      </div>
    )
  }
  return (
    <div role="group" aria-label="Harness" className="flex w-11 shrink-0 flex-col items-center gap-1 bg-inset py-1">
      {instances.map((instance) => {
        const label = harnessLabel(instance, instances)
        const unavailable = instance.unavailableReason !== undefined
        return (
          <IconButton
            key={instance.id}
            side="left"
            aria-pressed={instance.id === instanceId}
            aria-disabled={unavailable || undefined}
            label={unavailable ? `${label} · ${instance.unavailableReason}` : label}
            onClick={() =>
              unavailable
                ? onShowUnavailable(instance.id)
                : instance.id === instanceId
                  ? onShowUnavailable(undefined)
                  : onChange(instance.id)
            }
            className="text-muted-foreground"
          >
            <ProviderMark provider={instance.provider} className={cn(unavailable && 'opacity-50')} />
          </IconButton>
        )
      })}
    </div>
  )
}

/** In place of the models: why the chosen harness cannot start a session. */
export function HarnessUnavailable({ label, reason }: { label: string; reason: string }) {
  return (
    <div data-slot="harness-unavailable" className="flex flex-col gap-1 p-3 text-xs">
      <p className="font-medium text-foreground">{label}</p>
      <p className="text-muted-foreground">{reason}</p>
    </div>
  )
}

/** Under a started session's models: why the other harnesses are not offered. */
export function HarnessLockedNote() {
  return (
    <p className="flex items-center gap-1.5 border-t border-border px-3 py-2 text-xs text-muted-foreground">
      <LockIcon className="size-3 shrink-0" />
      Start a new session to use another harness.
    </p>
  )
}
