// Fixture support: the changes panel wired to local state, so the scope menu, folding and
// wrapping respond in the gallery.
import { useState } from 'react'
import { ChangesPanel } from './changes-panel'
import { filesByScope, scopes } from './changes-samples'
import type { ChangesState } from './changes-view'

export function ChangesDemo({
  state,
  scopeId = 'all',
  onBack,
  onClose
}: {
  state?: ChangesState
  scopeId?: string
  onBack?: () => void
  onClose?: () => void
}) {
  const [scope, setScope] = useState(scopeId)
  return (
    <ChangesPanel
      state={state ?? { kind: 'ready', files: filesByScope[scope] ?? [] }}
      scopes={scopes}
      scopeId={scope}
      onScopeChange={setScope}
      onBack={onBack}
      onClose={onClose ?? (() => undefined)}
      onRevert={() => undefined}
      onInitializeGit={() => undefined}
      onRetry={() => undefined}
      onLoadDiff={() => undefined}
    />
  )
}
