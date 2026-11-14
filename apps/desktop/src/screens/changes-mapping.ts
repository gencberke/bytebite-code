import type { SessionChanges } from '@/app-source/changes-source'
import type { ChangesBoundaryView } from '@/components/changes-panel/changes-boundary-view'
import type { ChangeScopeView, ChangesState } from '@/components/changes-panel/changes-view'

export function changesView(value: SessionChanges): ChangesState {
  if (value.data.kind !== 'ready') return value.data
  return {
    kind: 'ready',
    files: value.data.files.map((file) => ({
      ...file,
      tooLarge: file.availability === 'large',
      availability: file.availability === 'binary' || file.availability === 'loading' ? file.availability : undefined
    }))
  }
}

export function changesScopes(value: SessionChanges): ChangeScopeView[] {
  return [
    {
      id: 'all',
      label: 'All changes',
      detail: `${value.turns.filter((turn) => turn.status !== 'untracked').length} tracked turns`
    },
    ...value.turns.map((turn) => ({
      id: turn.turnId,
      label: `Turn ${turn.position + 1}`,
      revertible: turn.status === 'ready',
      detail:
        turn.status === 'untracked'
          ? 'Untracked'
          : turn.status === 'capturing'
            ? 'Pending'
            : turn.status === 'failed'
              ? 'Capture failed'
              : undefined
    }))
  ]
}

export function changesBoundary(value: SessionChanges): ChangesBoundaryView | undefined {
  if (value.git !== 'available') return undefined
  const selected =
    value.selectedScope === 'all' ? undefined : value.turns.find((turn) => turn.turnId === value.selectedScope)
  if (selected)
    return selected.status === 'untracked'
      ? { title: `Turn ${selected.position + 1} is untracked`, detail: 'No workspace checkpoint exists for this turn.' }
      : {
          title: `From before Turn ${selected.position + 1}`,
          detail:
            'Compared with the workspace snapshot before this turn, including changes made outside the conversation.'
        }
  const baseline = value.baselinePosition ?? 0
  return {
    title: baseline === 0 ? 'From the initial workspace baseline' : `Tracking from before Turn ${baseline + 1}`,
    detail:
      baseline === 0
        ? 'Workspace snapshots include changes made outside this conversation.'
        : 'Earlier turns are untracked. Initializing Git does not recreate their changes.'
  }
}

export function canRetryCapture(value: SessionChanges) {
  return value.turns.some(
    (turn) => turn.status === 'failed' && (value.selectedScope === 'all' || value.selectedScope === turn.turnId)
  )
}

export const captureFailureView: ChangesBoundaryView = {
  title: 'Workspace changes were not captured',
  detail: 'The conversation is saved. Review changes to retry the checkpoint.',
  failed: true
}
