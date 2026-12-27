import { createContext, useContext, useLayoutEffect, useState, useRef, useSyncExternalStore } from 'react'
import type { ListMemory } from '@/lib/list-memory'
import type { Project, SessionSummary, SessionFindResults } from '@/generated/contracts'
import type { RemoteClient } from './remote-client'
import type { SessionController } from './session-controller'
import { ViewStore } from './view-store'

/** One computer's Sessions, kept loaded while another computer is on screen. */
export type EnvironmentList = {
  id: string
  controller: SessionController
  /** Desktop navigation already includes the target computer. */
  sharedWindow?: boolean
  open(sessionId: string, archived?: boolean): void
  /** Starts a new Session there: in a Project, without one (null), or in the last one used. */
  draft(project?: Project | null): void
}

/** A row of a computer that is not on screen, being renamed or deleted where it is. */
export type RowChange = { list: EnvironmentList; session: SessionSummary; kind: 'rename' | 'delete' }

/** The computers whose Sessions form one list. Each registers itself; the environment menu orders them. */
export class EnvironmentLists {
  private readonly lists = new ViewStore<{ items: readonly EnvironmentList[] }>({ items: [] })
  /** `only` is the computer a phone's list is narrowed to. */
  readonly view = new ViewStore<{
    only?: string
    change?: RowChange
    failure?: { list: EnvironmentList; message: string }
  }>({})
  readonly memory: ListMemory = { scroll: 0 }
  /** The next screen opens on its Session instead of the list, on a phone. */
  arriving = false
  /** Browser workspaces mount one screen at a time. Only its registered
   * destination can adopt a validated message hit from the prior screen. */
  arrivingFind?: { list: EnvironmentList; hit: SessionFindResults }

  read = () => this.lists.read().items
  subscribe = this.lists.subscribe
  narrow = (only?: string) => this.view.publish({ ...this.view.read(), only })
  edit = (change?: RowChange) => this.view.publish({ ...this.view.read(), change })
  // A menu can act on a computer whose composer isn't visible in this window.
  feedback = (list: EnvironmentList) => (message?: string) => {
    const view = this.view.read()
    if (message ? !this.read().includes(list) : view.failure?.list !== list) return
    this.view.publish({ ...view, failure: message ? { list, message } : undefined })
  }
  register = (list: EnvironmentList) => {
    this.lists.publish({ items: [...this.read().filter((item) => item.id !== list.id), list] })
    return () => {
      this.lists.publish({ items: this.read().filter((item) => item !== list) })
      if (this.view.read().change?.list === list) this.edit()
      this.feedback(list)()
      if (this.arrivingFind?.list === list) this.arrivingFind = undefined
    }
  }
}

export const EnvironmentListsContext = createContext<EnvironmentLists | undefined>(undefined)

export function useEnvironmentLists() {
  return useState(() => new EnvironmentLists())[0]
}

type ComputerWindow = {
  readonly root: SessionController
  readonly view: { subscribe(listener: () => void): () => void }
  register(id: string, controller: SessionController): () => void
  hideSettings(): void
  active(): SessionController
  computer(controller: SessionController): string
  openAt(id: string, sessionId?: string, options?: { project?: Project | null; archived?: boolean }): Promise<boolean>
}

/** Register a desktop pairing and its sidebar as one lifetime. A browser has
 * one window per connected computer and changes its visible window instead. */
export function useListedWorkspace(
  id: string,
  controller: SessionController | undefined,
  workspace: ComputerWindow,
  owner?: EnvironmentLists
) {
  const shared = useContext(EnvironmentListsContext)
  const lists = owner ?? shared
  useLayoutEffect(() => {
    if (!controller || !lists) return
    const detach = controller === workspace.root ? undefined : workspace.register(id, controller)
    const sharedWindow = workspace.computer(controller) === id
    const remove = lists.register({
      id,
      controller,
      sharedWindow,
      open: (sessionId, archived) => {
        workspace.hideSettings()
        if (sharedWindow) void workspace.openAt(id, sessionId, { archived })
        else if (archived) void workspace.active().openArchived(sessionId)
        else void workspace.active().select(sessionId)
      },
      draft: (project) => {
        workspace.hideSettings()
        if (sharedWindow) void workspace.openAt(id, undefined, { project })
        else void workspace.active().openDraft(project)
      }
    })
    return () => {
      remove()
      detach?.()
    }
  }, [lists, id, controller, workspace])
}

export function useComputerSelection(
  client: RemoteClient,
  lists: EnvironmentLists,
  local: ComputerWindow,
  requested: string
) {
  // The Devices dialog can request a computer before its first snapshot. Tab
  // navigation also changes the focused computer, without opening another draft.
  const listed = useSyncExternalStore(lists.subscribe, lists.read)
  const lastChoice = useRef('local')
  useLayoutEffect(() => {
    if (requested === lastChoice.current || !listed.some((entry) => entry.id === requested)) return
    lastChoice.current = requested
    if (local.computer(local.active()) !== requested) void local.openAt(requested)
  }, [requested, listed, local])
  useLayoutEffect(
    () =>
      local.view.subscribe(() => {
        const id = local.computer(local.active())
        if (id === lastChoice.current) return
        lastChoice.current = id
        if ((client.read().peer?.grantId ?? 'local') !== id) client.choose(id === 'local' ? undefined : id)
      }),
    [client, local]
  )
}
