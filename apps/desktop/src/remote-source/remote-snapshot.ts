import type { DraftState, Snapshot } from '../generated/contracts'
import type { Reply, Request } from './history-reader'

export async function remoteSnapshot(
  request: Request,
  previous?: Snapshot,
  changed?: ReadonlySet<string>
): Promise<Snapshot> {
  if (previous && changed?.size && changed.size <= 32) {
    const { epoch, sequence, sessions } = await request(
      { kind: 'sessionRows', sessionIds: [...changed] },
      'sessionRows'
    )
    if (epoch === previous.epoch && sequence >= previous.sequence && sessions.every((s) => changed.has(s.id))) {
      // Omitted rows were removed or archived. Unchanged rows retain their
      // identities so an unrelated stream does not repaint the whole list.
      const merged = [...previous.sessions.filter((s) => !changed.has(s.id)), ...sessions]
      merged.sort((a, b) => b.lastActivityAtMs - a.lastActivityAtMs || a.id.localeCompare(b.id))
      return { ...previous, sequence, sessions: merged }
    }
  }
  const first = await request({ kind: 'overview', archived: false, offset: 0 }, 'overview')
  const { epoch, sequence, projects, sessions } = first
  let moved = false
  let offset = first.nextOffset
  while (offset !== null) {
    const page = await request({ kind: 'overview', archived: false, offset }, 'overview')
    if (page.epoch !== epoch || (page.nextOffset !== null && page.nextOffset <= offset))
      throw new Error('The session list changed. Refresh this computer.')
    if (page.sequence !== sequence) moved = true
    projects.push(...page.projects)
    sessions.push(...page.sessions)
    offset = page.nextOffset
  }
  const byId = new Map(sessions.map((s) => [s.id, s]))
  // A streaming Session can move across the paging boundary while the
  // overview is being read. Confirm only missing rows before closing a pane.
  if (moved && previous?.epoch === epoch) {
    const missing = previous.sessions.filter((s) => !byId.has(s.id)).map((s) => s.id)
    for (let i = 0; i < missing.length; i += 32) {
      const sessionIds = missing.slice(i, i + 32)
      const rows = await request({ kind: 'sessionRows', sessionIds }, 'sessionRows')
      if (rows.epoch !== epoch || rows.sequence < sequence || !rows.sessions.every((s) => sessionIds.includes(s.id)))
        throw new Error('The session list changed. Refresh this computer.')
      for (const row of rows.sessions) byId.set(row.id, row)
    }
  }
  const active = [...byId.values()]
  if (moved) active.sort((a, b) => b.lastActivityAtMs - a.lastActivityAtMs || a.id.localeCompare(b.id))
  return {
    epoch,
    sequence,
    projects: [...new Map(projects.map((p) => [p.id, p])).values()],
    sessions: active,
    providerUpdates: { checksEnabled: false, entries: [], manualCommands: [] },
    providerProfiles: [],
    removedProviders: [],
    restartContinuations: [],
    providerChecks: [],
    usageLimits: [],
    commandCatalogs: [],
    runtimeRecoveryError: null,
    storage: null,
    draft: null
  }
}

export function remoteDraft({ control, template, revision }: Reply<'sessionView'>): DraftState {
  if (!template || control.summary.archive) throw new Error('This session cannot be used to start another session.')
  const { providerInstance, projectId, nextModelSelection, latestModelSelection, nextWorkModes } = control.summary
  return {
    workModeRevision: revision,
    workModes: nextWorkModes,
    providerInstance,
    projectId,
    workspace: template.folder,
    provider: template.provider,
    checking: false,
    availability: null,
    selection: nextModelSelection ?? latestModelSelection,
    error: null,
    runtimeMode: template.mode
  }
}
