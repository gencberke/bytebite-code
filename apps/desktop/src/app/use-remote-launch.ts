import { useEffect, useState } from 'react'
import type { SessionSource } from '@/app-source/session-source'

export function useRemoteLaunch(
  source: SessionSource,
  preferred: string | undefined,
  enabled: boolean,
  projectId: string | null
) {
  const [failure, setFailure] = useState<string>()
  // A second pick of the same template retries a failed preparation.
  const [choice, select] = useState<{ id: string }>()
  const launch = choice?.id ?? preferred
  useEffect(() => {
    if (!enabled || !source.prepareStart) return
    setFailure(undefined)
    if (!launch) return
    let current = true
    void source.prepareStart(launch).catch((error: unknown) => {
      if (current) setFailure(error instanceof Error ? error.message : 'Check the project on the other computer.')
    })
    return () => {
      current = false
    }
  }, [source, launch, choice, enabled])

  return {
    failure:
      enabled && !launch && projectId
        ? 'Start a session in this project on the host first.'
        : enabled
          ? failure
          : undefined,
    onSelect(id: string) {
      setFailure(undefined)
      source.clearStart?.()
      select({ id })
    }
  }
}
