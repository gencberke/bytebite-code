// Fixture support: the status bar with its readouts wired to local state. By default it is
// Settings, provider updates and the provider usage readout; `planned` adds the M2 readouts of GEN-44 (resource
// usage, Keep awake), which the app's bar shows when its host reports them.
import { useState } from 'react'
import { KeepAwakeMenu } from './keep-awake-menu'
import { ProviderUpdateIndicator } from './provider-update-indicator'
import { ProviderUsageIndicator } from './provider-usage-indicator'
import { ResourceUsageIndicator } from './resource-usage-indicator'
import { StatusBar } from './status-bar'
import { providerUsage, resourceUsage, updatesIdle } from './status-bar-samples'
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
  keepAwakeFailure
}: StatusBarDemoProps) {
  const [mode, setMode] = useState<KeepAwakeMode>(initialMode)
  // A refused assertion holds nothing, whatever the mode asks for.
  const active = !keepAwakeFailure && (mode === 'on' || (mode === 'agent' && workingCount > 0))
  return (
    <StatusBar
      onOpenSettings={() => undefined}
      leading={
        <ProviderUpdateIndicator
          updates={updatesIdle}
          onRefresh={() => undefined}
          onUpdate={() => undefined}
          onDismiss={() => undefined}
        />
      }
    >
      <ProviderUsageIndicator usage={usage} onRefresh={() => undefined} defaultOpen={usageOpen} />
      {planned ? (
        <>
          <ResourceUsageIndicator usage={resources} onOpenSession={() => undefined} defaultOpen={resourcesOpen} />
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
