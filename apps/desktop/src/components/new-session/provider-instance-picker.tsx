import { ChevronDown } from 'lucide-react'
import { ProviderMark } from '@/components/session-list/provider-mark'
import { Button } from '@/components/ui/button'
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuRadioGroup,
  DropdownMenuRadioItem,
  DropdownMenuTrigger
} from '@/components/ui/dropdown-menu'
import type { ProviderInstanceView } from './new-session-view'

type ProviderInstancePickerProps = {
  instances: ProviderInstanceView[]
  instanceId: string
  onInstanceChange: (id: string) => void
  defaultOpen?: boolean
}

export const instanceLabel = (instance: ProviderInstanceView) =>
  instance.name ? `${instance.provider.name} · ${instance.name}` : instance.provider.name

/**
 * The provider instance the session runs with. It is chosen once, here: a session stays
 * with its provider (D-6). Every provider gets the same row (D-9).
 */
export function ProviderInstancePicker({ instances, instanceId, onInstanceChange, defaultOpen }: ProviderInstancePickerProps) {
  const current = instances.find((instance) => instance.id === instanceId)

  return (
    <DropdownMenu defaultOpen={defaultOpen} modal={false}>
      <DropdownMenuTrigger asChild>
        <Button variant="outline" size="sm" className="max-w-56" aria-label="Provider">
          {current ? <ProviderMark provider={current.provider} /> : null}
          <span className="truncate">{current ? instanceLabel(current) : 'Choose a provider'}</span>
          <ChevronDown className="text-muted-foreground" />
        </Button>
      </DropdownMenuTrigger>
      <DropdownMenuContent
        align="start"
        className="w-72"
        onFocusOutside={defaultOpen ? (event) => event.preventDefault() : undefined}
      >
        <DropdownMenuRadioGroup value={instanceId} onValueChange={onInstanceChange}>
          {instances.map((instance) => (
            <DropdownMenuRadioItem key={instance.id} value={instance.id} disabled={instance.unavailableReason !== undefined} className="items-start">
              <ProviderMark provider={instance.provider} className="mt-0.5" />
              <span className="flex min-w-0 flex-col gap-0.5">
                <span className="truncate">{instanceLabel(instance)}</span>
                {instance.unavailableReason ? <span className="text-xs text-muted-foreground">{instance.unavailableReason}</span> : null}
              </span>
            </DropdownMenuRadioItem>
          ))}
        </DropdownMenuRadioGroup>
      </DropdownMenuContent>
    </DropdownMenu>
  )
}
