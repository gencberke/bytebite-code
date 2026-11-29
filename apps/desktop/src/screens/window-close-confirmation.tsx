import { useSyncExternalStore } from 'react'
import type { WindowCloseSource } from '@/app-source/window-close-source'
import { CloseWindowDialog } from '@/components/app-shell/close-window-dialog'

/** The host's close question, wherever the window is: a Session, Settings or first run. */
export function WindowCloseConfirmation({ source }: { source: WindowCloseSource }) {
  const open = useSyncExternalStore(source.subscribe, source.read)
  return <CloseWindowDialog open={open} onCancel={source.cancel} onConfirm={source.confirm} />
}
