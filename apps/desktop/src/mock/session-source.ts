import type { SessionSource } from '../app-source/session-source'
import { createMockHistoryReader } from './history-reader.ts'
import type { MockWorld } from './mock-world'

export function createMockSessionSource(world: MockWorld): SessionSource {
  const reader = createMockHistoryReader(world)
  return {
    historyReader: {
      ...reader,
      async turns(sessionId, window) {
        if (window.kind === 'before') await world.history?.readOlder(sessionId)
        return reader.turns(sessionId, window)
      }
    },
    conversation: world.conversation,
    workspaces: world.workspaces && { managedWorkspace: world.workspaces.managedWorkspace },
    mockWorkspaces: world.workspaces,
    workControl: world.workControl,
    history: world.history,
    settings: world.settings,
    diagnostics: world.diagnostics,
    changes: world.changes,
    providers: world.providers,
    attachments: world.attachments,
    editor: world.editors?.attempts,
    revert: world.revert,
    commandId: world.id,
    submit: world.submit,
    submitWithAttachments: world.attachments ? world.submitWithAttachments : undefined,
    connect(observer) {
      let selected: string | undefined
      let closed = false
      const stop = world.listen((events) => {
        if (closed) return
        for (const event of events) observer.event(event)
        // Mock commits transitions before publishing their bounded events.
        if (
          events.some(({ update }) =>
            [
              'sessionChanged',
              'sessionRemoved',
              'projectChanged',
              'projectRemoved',
              'draftChanged',
              'storageChanged',
              'runtimeRecoveryChanged',
              'providerCheckChanged'
            ].includes(update.kind)
          )
        )
          observer.snapshot(world.snapshot())
      })
      const stopInvalidation = world.listenHistoryInvalidation((id) => {
        if (!closed && selected === id) observer.resync()
      })
      observer.snapshot(world.snapshot())
      return {
        async select(id) {
          if (closed) return
          selected = id
          world.history?.select(id)
        },
        close() {
          closed = true
          world.history?.select(undefined)
          stop()
          stopInvalidation()
        }
      }
    }
  }
}
