import { createContext, useContext, useLayoutEffect, useState } from 'react'
import type { ListMemory } from '@/lib/list-memory'
import type { Project, SessionSummary } from '@/generated/contracts'
import type { SessionController } from './session-controller'
import { ViewStore } from './view-store'

/** One computer's Sessions, kept loaded while another computer is on screen. */
export type EnvironmentList = {
  id: string
  controller: SessionController
  /** Makes it the Session on that computer's screen, before the screen shows. */
  open(sessionId: string): void
  /** Starts a new Session there: in a Project, without one (null), or in the last one used. */
  draft(project?: Project | null): void
}

/** A row of a computer that is not on screen, being renamed or deleted where it is. */
export type RowChange = { list: EnvironmentList; session: SessionSummary; kind: 'rename' | 'delete' }

/** The computers whose Sessions form one list. Each registers itself; the environment menu orders them. */
export class EnvironmentLists {
  private readonly lists = new ViewStore<{ items: readonly EnvironmentList[] }>({ items: [] })
  /** `only` is the computer a phone's list is narrowed to. */
  readonly view = new ViewStore<{ only?: string; change?: RowChange }>({})
  readonly memory: ListMemory = { scroll: 0 }
  /** The next screen opens on its Session instead of the list, on a phone. */
  arriving = false

  read = () => this.lists.read().items
  subscribe = this.lists.subscribe
  narrow = (only?: string) => this.view.publish({ ...this.view.read(), only })
  edit = (change?: RowChange) => this.view.publish({ ...this.view.read(), change })
  register = (list: EnvironmentList) => {
    this.lists.publish({ items: [...this.read().filter((item) => item.id !== list.id), list] })
    return () => {
      this.lists.publish({ items: this.read().filter((item) => item !== list) })
      if (this.view.read().change?.list === list) this.edit()
    }
  }
}

export const EnvironmentListsContext = createContext<EnvironmentLists | undefined>(undefined)

export function useEnvironmentLists() {
  return useState(() => new EnvironmentLists())[0]
}

/** Adds a computer's Sessions to the list for as long as its workspace is kept. */
export function useListedWorkspace(
  id: string,
  controller: SessionController,
  workspace: { hideSettings(): void; active(): SessionController },
  owner?: EnvironmentLists
) {
  const shared = useContext(EnvironmentListsContext)
  const lists = owner ?? shared
  useLayoutEffect(
    () =>
      lists?.register({
        id,
        controller,
        open: (sessionId) => {
          workspace.hideSettings()
          void workspace.active().select(sessionId)
        },
        draft: (project) => {
          workspace.hideSettings()
          void workspace.active().openDraft(project)
        }
      }),
    [lists, id, controller, workspace]
  )
}
