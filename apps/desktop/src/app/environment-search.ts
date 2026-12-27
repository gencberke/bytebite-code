import type { SessionSearchSource } from '../app-source/session-search-source'
import type { SessionController } from './session-controller'

/** One computer whose saved Sessions the search palette can read. */
export type SearchEnvironment = {
  id: string
  controller: SessionController
  source: SessionSearchSource
  /** False once the window knows the computer is offline; its read is skipped. */
  online?: boolean
}

type ListedEnvironment = { id: string; controller: SessionController }

/**
 * The computers to search: every connected environment in the list, narrowed to the
 * chosen computer on a phone, with the screen's own controller and source kept in place.
 */
export function searchEnvironments({
  lists,
  only,
  currentId,
  controller,
  source
}: {
  lists: readonly ListedEnvironment[]
  only?: string
  currentId: string
  controller: SessionController
  source: SessionSearchSource
}): SearchEnvironment[] {
  const narrowed = only !== undefined && lists.some((list) => list.id === only)
  const listed = narrowed ? lists.filter((list) => list.id === only) : lists
  const found: SearchEnvironment[] = []
  const seen = new Set<string>()
  for (const list of listed) {
    const current = list.id === currentId
    const reader = current ? source : list.controller.source.sessionSearch
    if (!reader) continue
    seen.add(list.id)
    found.push({ id: list.id, controller: current ? controller : list.controller, source: reader })
  }
  if (!narrowed && !seen.has(currentId)) found.push({ id: currentId, controller, source })
  return found
}

const identities = new WeakMap<object, number>()
let nextIdentity = 1

function identityOf(value: object) {
  let identity = identities.get(value)
  if (identity === undefined) identities.set(value, (identity = nextIdentity++))
  return identity
}

/** A stable key for the searchable computers, their readers and reachability. */
export function searchEnvironmentKey(environments: readonly SearchEnvironment[]) {
  return environments
    .map((environment) =>
      [
        environment.id,
        identityOf(environment.controller),
        identityOf(environment.source),
        environment.online === false ? 'offline' : 'online'
      ].join('\u001f')
    )
    .join('\u001e')
}
