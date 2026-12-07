// Fixture support: the status bar with its readouts wired to local state. By default it is the bar
// the app shows today: Settings and the provider usage readout. `planned` adds the M2 readouts
// drawn for GEN-44 (resource usage, Keep awake), which the app does not have yet.
import { useState } from 'react'
import { KeepAwakeMenu } from './keep-awake-menu'
import { ProviderUsageIndicator } from './provider-usage-indicator'
import { ResourceUsageIndicator } from './resource-usage-indicator'
import { StatusBar } from './status-bar'
import { providerUsage, resourceUsage } from './status-bar-samples'
import type { KeepAwakeMode, ResourceUsageView, UsageView } from './status-bar-view'

export type StatusBarDemoProps = {
  usage?: UsageView
  resources?: ResourceUsageView
  /** Sessions with a running Turn: Agent mode keeps the computer awake while there is one. */
  workingCount?: number
  initialMode?: KeepAwakeMode
  usageOpen?: boolean
  resourcesOpen?: boolean
  keepAwakeOpen?: boolean
  /** Planned (GEN-44): the resource readout and Keep awake after the usage readout. */
  planned?: boolean
  /** Pending (GEN-44): the system refused Keep awake's assertion, with this reason. */
  keepAwakeFailure?: string
  /** Pending (GEN-44): the resource popover's shared runtime as a row (A) or a group (C). */
  sharedRuntime?: 'row' | 'group'
}

export function StatusBarDemo({
  usage = providerUsage,
  resources = resourceUsage,
  workingCount = 2,
  initialMode = 'agent',
  usageOpen,
  resourcesOpen,
  keepAwakeOpen,
  planned = false,
  keepAwakeFailure,
  sharedRuntime
}: StatusBarDemoProps) {
  const [mode, setMode] = useState<KeepAwakeMode>(initialMode)
  // A refused assertion holds nothing, whatever the mode asks for.
  const active = !keepAwakeFailure && (mode === 'on' || (mode === 'agent' && workingCount > 0))
  return (
    <StatusBar onOpenSettings={() => undefined}>
      <ProviderUsageIndicator usage={usage} onRefresh={() => undefined} defaultOpen={usageOpen} />
      {planned ? (
        <>
          <ResourceUsageIndicator
            usage={resources}
            onOpenSession={() => undefined}
            defaultOpen={resourcesOpen}
            sharedRuntime={sharedRuntime}
          />
          <KeepAwakeMenu
            keepAwake={{ mode, active, failure: keepAwakeFailure }}
            onModeChange={setMode}
            defaultOpen={keepAwakeOpen}
          />
        </>
      ) : null}
    </StatusBar>
  )
}
