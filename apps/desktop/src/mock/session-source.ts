import type { SessionSource } from '../app-source/session-source'
import { SessionDetailState } from '../app/session-detail-state.ts'
import type { MockWorld } from './mock-world'

export function createMockSessionSource(world: MockWorld): SessionSource {
  return {
    conversation: world.conversation,
    workspaces: world.workspaces,
    workControl: world.workControl,
    history: world.history,
    settings: world.settings,
    diagnostics: world.diagnostics,
    changes: world.changes,
    providers: world.providers,
    attachments: world.attachments,
    revert: world.revert,
    commandId: world.id,
    submit: world.submit,
    submitWithAttachments: world.attachments ? world.submitWithAttachments : undefined,
    connect(observer) {
      const state = new SessionDetailState()
      let selected: string | undefined
      let closed = false
      const stop = world.listen((events) => {
        if (closed) return
        for (const event of events) {
          const update = event.update
          if (update.kind === 'sessionRemoved') {
            if (selected === update.sessionId) {
              selected = undefined
              state.reset()
              observer.detail(undefined)
            }
            observer.removed(update.sessionId)
          }
          if (update.kind === 'sessionChanged' && selected === update.session.id) {
            const previous = state.read()?.session
            const current = world.sessions.get(selected)
            if (
              previous &&
              current &&
              (previous.turns.length > current.turns.length ||
                previous.items.length > current.items.length ||
                previous.requests.length > current.requests.length)
            ) {
              const detail = world.detail(selected)
              state.reset(detail)
              observer.detail(detail)
              continue
            }
          }
          if (state.apply(event)) observer.detail(state.read())
        }
        if (
          events.some(({ update }) =>
            [
              'sessionChanged',
              'sessionRemoved',
              'projectChanged',
              'projectRemoved',
              'draftChanged',
              'storageChanged',
              'runtimeRecoveryChanged'
            ].includes(update.kind)
          )
        )
          observer.snapshot(world.snapshot())
      })
      observer.snapshot(world.snapshot())
      return {
        items: state,
        async select(id) {
          if (closed) return
          selected = id
          world.history?.select(id)
          const detail = id ? world.detail(id) : undefined
          state.reset(detail)
          observer.detail(detail)
          if (id && !detail) observer.removed(id)
        },
        close() {
          closed = true
          world.history?.select(undefined)
          stop()
        }
      }
    }
  }
}
