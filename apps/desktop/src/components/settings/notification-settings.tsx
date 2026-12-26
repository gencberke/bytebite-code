import { useEffect } from 'react'
import { ExclamationMarkCircleIcon } from '@/components/ui/icons'
import { PendingIcon } from '@/components/ui/pending-icon'
import { SettingsGroup, SettingsRow, SwitchRow } from './settings-rows'
import type { NotificationSettingsValue, NotificationSettingsView } from './notification-settings-view'
import { notificationLabels as labels } from './notification-settings-wording'

/** Why the master switch cannot show notifications, in place of its description. */
function BlockedReason({ children }: { children: string }) {
  return (
    <span data-slot="notification-block" className="flex gap-1.5">
      <ExclamationMarkCircleIcon aria-hidden="true" className="mt-px size-3.5 shrink-0" />
      <span>{children}</span>
    </span>
  )
}

/**
 * R6: desktop notifications while ByteBite Code is in the background (notifications spec). The
 * master switch and the two categories are the approved page; the category switches keep their
 * values, disabled, while the master is off. A denied permission says how to allow it, a build that
 * cannot notify offers no switch and says so, and asking macOS shows progress on the switch.
 */
export function NotificationSettings({
  view,
  onValueChange,
  onOpen
}: {
  view: NotificationSettingsView
  onValueChange: (value: NotificationSettingsValue) => void
  /** The page opened: macOS may have changed the permission since it was last read. */
  onOpen?: () => void
}) {
  useEffect(() => onOpen?.(), [onOpen])
  const { value, block, asking = false } = view
  // A build that cannot notify offers no switch to turn on, only the reason.
  if (block === 'unavailable' && !value.enabled)
    return (
      <SettingsGroup title={labels.group} description={labels.groupDescription}>
        <SettingsRow label={labels.master} description={<BlockedReason>{labels.unavailable}</BlockedReason>} />
      </SettingsGroup>
    )
  const masterDescription = asking ? (
    labels.asking
  ) : block === 'denied' ? (
    <BlockedReason>{labels.denied}</BlockedReason>
  ) : block === 'unavailable' ? (
    <BlockedReason>{labels.unavailable}</BlockedReason>
  ) : undefined
  // Nothing is delivered while macOS blocks notifications, so the categories wait like the master off.
  const categoriesOff = !value.enabled || block !== undefined
  return (
    <SettingsGroup title={labels.group} description={labels.groupDescription}>
      <SwitchRow
        label={labels.master}
        description={masterDescription}
        checked={value.enabled}
        disabled={asking}
        dimmed={false}
        busy={asking}
        onChange={(enabled) => onValueChange({ ...value, enabled })}
      >
        {asking ? <PendingIcon className="size-3.5 text-muted-foreground" /> : null}
      </SwitchRow>
      <SwitchRow
        label={labels.workCompletes}
        description={labels.workCompletesDescription}
        checked={value.workCompletes}
        disabled={categoriesOff}
        onChange={(workCompletes) => onValueChange({ ...value, workCompletes })}
      />
      <SwitchRow
        label={labels.inputNeeded}
        description={labels.inputNeededDescription}
        checked={value.inputNeeded}
        disabled={categoriesOff}
        onChange={(inputNeeded) => onValueChange({ ...value, inputNeeded })}
      />
    </SettingsGroup>
  )
}
