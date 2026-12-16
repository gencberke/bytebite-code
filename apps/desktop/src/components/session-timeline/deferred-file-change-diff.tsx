import { PendingIcon } from '@/components/ui/pending-icon'
import { deferComponent } from '@/lib/defer-component'

/** Load the shared patch renderer when the reader first expands a diff. */
export const DeferredFileChangeDiff = deferComponent(
  () => import('./file-change-diff').then(({ FileChangeDiff }) => FileChangeDiff),
  <PendingIcon />
)
