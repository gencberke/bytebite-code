import { useContext, useMemo, useSyncExternalStore } from 'react'
import type { BackgroundSessions } from '@/app-source/background-tasks-source'
import { EnvironmentListsContext, type EnvironmentList, type EnvironmentLists } from '@/app/environment-lists'
import type { SessionController } from '@/app/session-controller'
import { EnvironmentContext, type EnvironmentMenu } from '@/components/remote/environment'
import type { SessionDevice } from '@/components/session-list/session-list-view'
import type { WorkspaceCheckout } from '@/generated/contracts'
import { workSummary } from '@/components/session-list/session-list-wording'
import { activitySections } from './activity-sections'
import { listedSessions } from './session-list-mapping'
import { subscribeToNothing } from './session-background-tasks'

/** One computer's part of the Session list. */
export type ListedEnvironment = {
  id: string
  controller: SessionController
  /** Named once the list could hold more than this computer. */
  device?: SessionDevice
  /** Absent for the computer on screen. */
  other?: EnvironmentList
  projects: ReturnType<SessionController['sidebar']['read']>['projects']
  sessions: ReturnType<SessionController['sidebar']['read']>['sessions']
  readAtMs?: Readonly<Record<string, number>>
  background?: BackgroundSessions
  checkouts?: ReadonlyMap<string, WorkspaceCheckout>
}

const none: readonly EnvironmentList[] = []

/** The computer whose saved choice of view the whole list follows: the first one, so it does not
 * change with the computer on screen. */
export function listOwner(
  environments: EnvironmentLists | undefined,
  menu: EnvironmentMenu | undefined,
  controller: SessionController
) {
  const lists = environments?.read() ?? none
  for (const { id } of menu?.computers ?? []) {
    const list = lists.find((item) => item.id === id)
    if (list) return list.controller
  }
  return controller
}

function readList(controller: SessionController, checkouts: boolean) {
  return {
    sidebar: controller.sidebar.read(),
    background: controller.source.backgroundTasks?.backgroundTaskSessions(),
    checkouts: checkouts ? controller.source.sessionCheckouts?.read() : undefined
  }
}

/** Every computer's Sessions in the menu's order, the one on screen included. */
export function useMergedLists(controller: SessionController, activity: boolean): ListedEnvironment[] {
  const menu = useContext(EnvironmentContext)
  const environments = useContext(EnvironmentListsContext)
  const lists = useSyncExternalStore(environments?.subscribe ?? subscribeToNothing, () => environments?.read() ?? none)
  // A split or the Dashboard may render a computer other than the focused one.
  const current =
    lists.find((list) => list.controller === controller)?.id ??
    lists.find((list) => list.controller.source.draftScope === controller.source.draftScope)?.id ??
    menu?.id
  const others = useMemo(() => lists.filter((list) => list.id !== current), [lists, current])
  const store = useMemo(() => {
    const controllers = [controller, ...others.map((list) => list.controller)]
    let last: ReturnType<typeof readList>[] = []
    return {
      subscribe: (listener: () => void) => {
        const stops = controllers.flatMap(({ sidebar, source }) => [
          sidebar.subscribe(listener),
          source.backgroundTasks?.subscribe(listener),
          activity ? source.sessionCheckouts?.subscribe(listener) : undefined,
          activity ? source.sessionCheckouts?.watch() : undefined
        ])
        return () => {
          for (const stop of stops.toReversed()) stop?.()
        }
      },
      read: () => {
        const next = controllers.map((item) => readList(item, activity))
        const same = next.every(
          (item, index) =>
            item.sidebar === last[index]?.sidebar &&
            item.background === last[index]?.background &&
            item.checkouts === last[index]?.checkouts
        )
        return same && last.length ? last : (last = next)
      }
    }
  }, [controller, others, activity])
  const visible = useSyncExternalStore(store.subscribe, store.read)
  const computers = menu?.computers
  // Publish a new list when its sources, order or rows change. Consumers can
  // depend on this list even as computers are added, revoked or replaced.
  return useMemo(() => {
    const remote = controller.source.draftScope !== undefined
    const order = computers ?? []
    const place = (id: string) => {
      const index = order.findIndex((computer) => computer.id === id)
      return index < 0 ? order.length : index
    }
    const device = (id: string): SessionDevice | undefined => {
      const computer = order.find((item) => item.id === id)
      return computer && (others.length || remote)
        ? { name: computer.name, kind: computer.kind, online: computer.online }
        : undefined
    }
    const listed = (item: ReturnType<typeof readList>) => ({
      projects: item.sidebar.projects,
      readAtMs: item.sidebar.readAtMs,
      background: item.background,
      checkouts: item.checkouts,
      sessions: listedSessions(item.sidebar.sessions)
    })
    const id = current ?? ''
    return [
      { id, controller, device: device(id), ...listed(visible[0]!) },
      ...others.map((other, index) => ({
        id: other.id,
        controller: other.controller,
        device: device(other.id),
        other,
        ...listed(visible[index + 1]!)
      }))
    ].sort((a, b) => place(a.id) - place(b.id))
  }, [visible, computers, current, controller, others])
}

/** How much waits and runs on each computer, by its place in the list. */
export function useListSummaries(lists: EnvironmentLists): ReadonlyMap<string, string> {
  const entries = useSyncExternalStore(lists.subscribe, lists.read)
  const store = useMemo(() => {
    let last = ''
    let summaries: ReadonlyMap<string, string> = new Map()
    return {
      subscribe: (listener: () => void) => {
        const stops = entries.map(({ controller }) => controller.sidebar.subscribe(listener))
        return () => stops.forEach((stop) => stop())
      },
      read: () => {
        const next = entries.flatMap(({ id, controller }): [string, string][] => {
          const background = controller.source.backgroundTasks?.backgroundTaskSessions()
          const sections = activitySections(
            listedSessions(controller.sidebar.read().sessions),
            { attention: true, lastActivity: false },
            (session) => background?.get(session.id),
            0
          )
          const count = (section: string) => sections.find((item) => item.id === section)?.count
          const summary = workSummary(count('needs-you'), count('working'))
          return summary ? [[id, summary]] : []
        })
        const key = JSON.stringify(next)
        if (key !== last) {
          last = key
          summaries = new Map(next)
        }
        return summaries
      }
    }
  }, [entries])
  return useSyncExternalStore(store.subscribe, store.read)
}
