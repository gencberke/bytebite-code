import { useMemo, useSyncExternalStore } from 'react'
import type { SessionController } from '@/app/session-controller'
import { KeepAwakeMenu } from '@/components/status-bar/keep-awake-menu'
import { ResourceUsageIndicator } from '@/components/status-bar/resource-usage-indicator'
import { keepAwakeView } from './keep-awake-mapping'
import { resourceUsageView } from './resource-usage-mapping'

const unsubscribe = () => () => undefined

/**
 * Keep awake's cup in the status bar (GEN-44), shown once the host reports its status. It reads
 * its own source, so a status change re-renders only the cup.
 */
export function KeepAwakeReadout({ controller }: { controller: SessionController }) {
  const source = controller.source.keepAwake
  const status = useSyncExternalStore(source?.subscribe ?? unsubscribe, () => source?.read())
  if (!status) return null
  return <KeepAwakeMenu keepAwake={keepAwakeView(status)} onModeChange={(mode) => void controller.setKeepAwake(mode)} />
}

/**
 * The resource readout (GEN-44): the engine samples only while its tooltip or popover shows, and
 * the samples re-render only this icon. A Session's row opens that Session.
 */
export function ResourceUsageReadout({ controller }: { controller: SessionController }) {
  const source = controller.source.resourceUsage
  const sample = useSyncExternalStore(source?.subscribe ?? unsubscribe, () => source?.read())
  const usage = useMemo(() => (sample ? resourceUsageView(sample) : undefined), [sample])
  if (!source) return null
  return (
    <ResourceUsageIndicator usage={usage} onWatch={source.watch} onOpenSession={(id) => void controller.select(id)} />
  )
}
