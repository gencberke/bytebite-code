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
  let offset = first.nextOffset
  while (offset !== null) {
    const page = await request({ kind: 'overview', archived: false, offset }, 'overview')
    if (page.epoch !== epoch || (page.nextOffset !== null && page.nextOffset <= offset))
      throw new Error('The session list changed. Refresh this computer.')
    projects.push(...page.projects)
    sessions.push(...page.sessions)
    offset = page.nextOffset
  }
  // A running session can move between pages while the host is streaming.
  return {
    epoch,
    sequence,
    projects: [...new Map(projects.map((p) => [p.id, p])).values()],
    sessions: [...new Map(sessions.map((s) => [s.id, s])).values()],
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
