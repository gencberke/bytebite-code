import { defineFixture } from '@/fixtures/define-fixture'
import { ChangesBoundary } from './changes-boundary'
import { initialBoundary, laterBoundary, failedCapture } from './changes-boundary-samples'
import { ChangesPanel } from './changes-panel'
import { filesByScope } from './changes-samples'
import type { ChangesState } from './changes-view'

function Frame({
  later = false,
  state = { kind: 'ready', files: filesByScope.all! }
}: {
  later?: boolean
  state?: ChangesState
}) {
  return (
    <div className="flex h-160 w-120 flex-col rounded-xl border bg-panel text-foreground">
      <ChangesPanel
        state={state}
        scopes={[{ id: 'all', label: 'All changes', detail: '2 tracked turns' }]}
        scopeId="all"
        onScopeChange={() => {}}
        onClose={() => {}}
        notice={<ChangesBoundary view={later ? laterBoundary : initialBoundary} />}
      />
    </div>
  )
}
export const initial = defineFixture({ render: () => <Frame /> })
export const initialized = defineFixture({ render: () => <Frame later state={{ kind: 'ready', files: [] }} /> })
export const binary = defineFixture({
  render: () => (
    <Frame
      state={{
        kind: 'ready',
        files: [
          {
            path: 'assets/image.png',
            change: 'modified',
            additions: 0,
            deletions: 0,
            hunks: [],
            availability: 'binary'
          }
        ]
      }}
    />
  )
})
export const loadingFile = defineFixture({
  render: () => (
    <Frame
      state={{
        kind: 'ready',
        files: [
          {
            path: 'data/snapshot.json',
            change: 'modified',
            additions: 1200,
            deletions: 300,
            hunks: [],
            availability: 'loading'
          }
        ]
      }}
    />
  )
})
export const captureFailed = defineFixture({
  render: () => (
    <div className="w-120 bg-chat-pane">
      <ChangesBoundary view={failedCapture} onReview={() => {}} />
    </div>
  )
})
