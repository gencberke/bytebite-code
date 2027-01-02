import { useLayoutEffect, useState } from 'react'

type Followed = { ids: Set<string>; userTurn?: string }
// Kept for the app's run only: an old Session opens without a notch for work that ended long ago.
const followedByOwner = new WeakMap<object, Map<string, Followed>>()

function followedIn(owner: object, sessionId: string) {
  let sessions = followedByOwner.get(owner)
  if (!sessions) followedByOwner.set(owner, (sessions = new Map()))
  let followed = sessions.get(sessionId)
  if (!followed) sessions.set(sessionId, (followed = { ids: new Set() }))
  return followed
}

/**
 * The subagents a Session has shown at work, so its composer can still say how they ended. One that
 * ended is dropped once the user `seen` it, or once their next message starts a Turn.
 */
export function useFollowedSubagents(
  owner: object,
  sessionId: string,
  { running, seen, userTurn }: { running: readonly string[]; seen: boolean; userTurn?: string }
): ReadonlySet<string> {
  const followed = followedIn(owner, sessionId)
  const [, redraw] = useState(0)
  const key = running.join('\n')
  useLayoutEffect(() => {
    const working = new Set(key ? key.split('\n') : [])
    const sent = !!userTurn && !!followed.userTurn && followed.userTurn !== userTurn
    if (userTurn) followed.userTurn = userTurn
    let dropped = false
    if (seen || sent) for (const id of followed.ids) if (!working.has(id)) dropped = followed.ids.delete(id) || dropped
    for (const id of working) followed.ids.add(id)
    if (dropped) redraw((value) => value + 1)
  }, [key, seen, userTurn, followed])
  return followed.ids
}
