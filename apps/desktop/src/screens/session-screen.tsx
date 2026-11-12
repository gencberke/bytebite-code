import { useEffect, useRef, useState } from 'react'
import { AppShell } from '@/components/app-shell/app-shell'
import { Composer } from '@/components/composer/composer'
import { Ellipsis } from 'lucide-react'
import { SessionSidebar } from './session-sidebar'
import { SessionDropdownMenuItems, type SessionMenuActions } from '@/components/session-list/session-menu'
import { DeleteSessionDialog } from '@/components/session-list/delete-session-dialog'
import { ProjectPicker } from '@/components/new-session/project-picker'
import { DropdownMenu, DropdownMenuContent, DropdownMenuTrigger } from '@/components/ui/dropdown-menu'
import { SessionItem } from './session-item'
import { ProviderSetup } from '@/components/new-session/provider-setup'
import { providerSetup } from './setup-mapping'
import { ApprovalCard } from '@/components/session-requests/approval-card'
import { RequestReceipt } from '@/components/session-requests/request-receipt'
import { approvalView, requestReceipt } from './request-mapping'
import { PlainNotice, TonedNotice } from '@/components/session-timeline/notice-row'
import { SessionTurn } from '@/components/session-timeline/session-turn'
import { UserMessage } from '@/components/session-timeline/user-message'
import { SessionView } from '@/components/session-view/session-view'
import { StatusBar } from '@/components/status-bar/status-bar'
import { Button } from '@/components/ui/button'
import type { Command, Project, SessionDetail, SessionSummary, Snapshot } from '@/generated/contracts'
import { useShortcuts } from '@/lib/use-shortcuts'
import { composerTurn } from './composer-mapping'
import { connectEngine, dispatch, quitApp, chooseWorkspace } from './engine-connection'
import { orderedProjects, orderedSessions, projectView, recentFolders } from './session-list-mapping'
import { turnBar, userMessage } from './timeline-mapping'

export function SessionScreen() {
  const [snapshot, setSnapshot] = useState<Snapshot>()
  const [detail, setDetail] = useState<SessionDetail>()
  const [selected, setSelected] = useState<string>()
  const [draftProjectId, setDraftProjectId] = useState<string | null>(null)
  const desiredProjectId = useRef<string | null>(null)
  const [renaming, setRenaming] = useState<string>()
  const [deleting, setDeleting] = useState<SessionSummary>()
  const selectionQueue = useRef<Promise<void>>(Promise.resolve())
  const selectionGeneration = useRef(0)
  const selectionPendingRef = useRef(true)
  const [selectionPending, setSelectionPending] = useState(true)
  const selectedRef = useRef<string | undefined>(undefined)
  const configureQueue = useRef<Promise<void>>(Promise.resolve())
  const configureGeneration = useRef(0)
  const configurePendingRef = useRef(false)
  const [configurePending, setConfigurePending] = useState(false)
  const desiredSelection = useRef<string | undefined>(undefined)
  const inFlightSelection = useRef<{ id?: string; removed: boolean } | undefined>(undefined)
  const knownProjects = useRef(new Set<string>())
  const connection = useRef<ReturnType<typeof connectEngine>>(null)
  const [error, setError] = useState<string>()
  const [draft, setDraft] = useState('')
  const [sending, setSending] = useState(false)
  const [collapsed, setCollapsed] = useState(false)
  const [workspaceDraft, setWorkspaceDraft] = useState({ value: '', checked: true })
  const workspace = workspaceDraft.value
  const storageError = snapshot?.storage?.error
  const setup = snapshot?.setup
  const versionWarning = setup?.untestedVersion
  const versionBlocked = !!versionWarning && setup?.acknowledgedVersion !== versionWarning
  const recoveryError = snapshot?.runtimeRecoveryError
  useEffect(() => {
    if (setup) setWorkspaceDraft((current) => (current.checked ? { value: setup.workspace, checked: true } : current))
  }, [setup?.workspace])
  useEffect(() => {
    if (!snapshot) return
    const current = new Set(snapshot.projects.map((project) => project.id))
    if (draftProjectId && knownProjects.current.has(draftProjectId) && !current.has(draftProjectId)) {
      desiredProjectId.current = null
      setDraftProjectId(null)
    }
    knownProjects.current = current
  }, [snapshot, draftProjectId])
  const [now, setNow] = useState(Date.now)
  const submitting = useRef(false)
  const session = detail?.session
  const turn = session?.turns.at(-1)
  const active = turn?.status === 'working' || turn?.status === 'stopping'

  useEffect(() => {
    connection.current = connectEngine(setSnapshot, setDetail, setError, (removed) => {
      if (inFlightSelection.current?.id === removed) inFlightSelection.current.removed = true
      if (desiredSelection.current === removed) {
        const invalidated = ++selectionGeneration.current
        desiredSelection.current = undefined
        selectedRef.current = undefined
        setSelected(undefined)
        void connection.current?.select(undefined)
        if (selectionPendingRef.current) {
          selectionQueue.current = selectionQueue.current.finally(() => {
            if (selectionGeneration.current === invalidated) {
              selectionPendingRef.current = false
              setSelectionPending(false)
            }
          })
        }
      } else {
        if (selectedRef.current === removed) selectedRef.current = undefined
        setSelected((current) => (current === removed ? undefined : current))
      }
    })
    // The engine may have survived a renderer reload; a new screen starts on the draft.
    void select()
    return () => connection.current?.close()
  }, [])
  const select = (id?: string) => {
    desiredSelection.current = id
    selectionPendingRef.current = true
    setSelectionPending(true)
    const generation = ++selectionGeneration.current
    selectionQueue.current = selectionQueue.current
      .catch(() => {})
      .then(async () => {
        const flight = { id, removed: false }
        inFlightSelection.current = flight
        try {
          const receipt = await dispatch({
            kind: 'selectSession',
            commandId: crypto.randomUUID(),
            sessionId: id ?? null
          })
          if (flight.removed) return
          if (!receipt.accepted) {
            if (generation === selectionGeneration.current) setError(receipt.error ?? 'Selection was rejected')
            return
          }
          // Reflect each accepted engine selection while later selections remain queued.
          selectedRef.current = id
          setSelected(id)
          if (generation === selectionGeneration.current) setError(undefined)
          void connection.current?.select(id)
        } finally {
          if (inFlightSelection.current === flight) inFlightSelection.current = undefined
        }
      })
      .catch((error: unknown) => {
        if (generation === selectionGeneration.current) setError(String(error))
      })
      .finally(() => {
        if (generation === selectionGeneration.current) {
          selectionPendingRef.current = false
          setSelectionPending(false)
        }
      })
    return selectionQueue.current
  }
  const action = async (command: Command) => {
    try {
      const receipt = await dispatch(command)
      if (!receipt.accepted) setError(receipt.error ?? 'Action was rejected')
      return receipt.accepted
    } catch (error) {
      setError(String(error))
      return false
    }
  }
  useEffect(() => {
    if (!active) return
    const timer = window.setInterval(() => setNow(Date.now()), 1000)
    return () => window.clearInterval(timer)
  }, [active])
  const allSessions = orderedSessions(snapshot?.sessions ?? [])
  const allProjects = orderedProjects(snapshot?.projects ?? [])
  const listOrder = [
    ...allSessions.filter((row) => row.pinned),
    ...allProjects.flatMap((project) => allSessions.filter((row) => !row.pinned && row.projectId === project.id)),
    ...allSessions.filter((row) => !row.pinned && !row.projectId)
  ]
  const changeSelection = (step: number) => {
    if (!listOrder.length) return
    const current = listOrder.findIndex((row) => row.id === selected)
    const next =
      current < 0 ? (step > 0 ? 0 : listOrder.length - 1) : Math.max(0, Math.min(listOrder.length - 1, current + step))
    void select(listOrder[next]!.id)
  }
  useShortcuts({
    'toggle-sidebar': () => setCollapsed((value) => !value),
    'new-session': () => {
      void openDraft()
    },
    'previous-session': () => changeSelection(-1),
    'next-session': () => changeSelection(1)
  })

  const send = async () => {
    if (
      selectionPendingRef.current ||
      configurePendingRef.current ||
      selectedRef.current !== selected ||
      unavailable ||
      submitting.current ||
      active ||
      !snapshot ||
      !draft.trim()
    )
      return
    submitting.current = true
    setSending(true)
    setError(undefined)
    try {
      const receipt = await dispatch(
        selected
          ? { kind: 'sendMessage', commandId: crypto.randomUUID(), sessionId: selected, text: draft }
          : { kind: 'startSession', commandId: crypto.randomUUID(), text: draft }
      )
      if (!receipt.accepted) setError(receipt.error ?? 'Message was rejected')
      else {
        setDraft('')
        void select(receipt.sessionId ?? undefined)
      }
    } catch (error) {
      setError(String(error))
    } finally {
      submitting.current = false
      setSending(false)
    }
  }
  const stop = async () => {
    if (!session || !turn || turn.status !== 'working') return
    try {
      const receipt = await dispatch({
        kind: 'interrupt',
        commandId: crypto.randomUUID(),
        sessionId: session.id,
        turnId: turn.id
      })
      if (!receipt.accepted) setError(receipt.error ?? 'Stop was rejected')
    } catch (error) {
      setError(String(error))
    }
  }
  const configure = (
    model: string | null = null,
    effort: string | null = null,
    path = workspace,
    projectId = draftProjectId
  ) => {
    const generation = ++configureGeneration.current
    configurePendingRef.current = true
    setConfigurePending(true)
    configureQueue.current = configureQueue.current
      .catch(() => {})
      .then(async () => {
        const receipt = await dispatch({
          kind: 'configure',
          commandId: crypto.randomUUID(),
          workspace: path,
          projectId,
          model,
          effort
        })
        if (generation !== configureGeneration.current) return
        setError(receipt.accepted ? undefined : (receipt.error ?? 'Setup was rejected'))
        if (receipt.accepted)
          setWorkspaceDraft((current) => ({
            ...current,
            checked: current.value === path && desiredProjectId.current === projectId
          }))
      })
      .catch((error: unknown) => {
        if (generation === configureGeneration.current) setError(String(error))
      })
      .finally(() => {
        if (generation === configureGeneration.current) {
          configurePendingRef.current = false
          setConfigurePending(false)
        }
      })
    return configureQueue.current
  }
  const openDraft = async (project?: Project) => {
    const pending = select()
    const generation = selectionGeneration.current
    await pending
    if (generation !== selectionGeneration.current || selectedRef.current !== undefined) return
    if (project) {
      desiredProjectId.current = project.id
      setDraftProjectId(project.id)
      setWorkspaceDraft({ value: project.root, checked: false })
      await configure(null, null, project.root, project.id)
    }
  }
  const chooseTarget = async (path: string, projectId: string | null) => {
    desiredProjectId.current = projectId
    setDraftProjectId(projectId)
    setWorkspaceDraft({ value: path, checked: false })
    await configure(null, null, path, projectId)
  }
  const addProject = async () => {
    try {
      const path = await chooseWorkspace()
      if (!path) return
      const receipt = await dispatch({ kind: 'addProject', commandId: crypto.randomUUID(), folder: path })
      if (!receipt.accepted || !receipt.projectId) {
        setError(receipt.error ?? 'Project could not be added')
        return
      }
      await chooseTarget(path, receipt.projectId)
    } catch (error) {
      setError(String(error))
    }
  }
  const sessionActions = (row: SessionSummary): SessionMenuActions => ({
    onRename: () => {
      setCollapsed(false)
      setRenaming(row.id)
    },
    onTogglePin: () => {
      void action({ kind: 'pinSession', commandId: crypto.randomUUID(), sessionId: row.id, pinned: !row.pinned })
    },
    onToggleUnread: () => {
      void action({ kind: 'markSession', commandId: crypto.randomUUID(), sessionId: row.id, unread: !row.unread })
    },
    onPromote: row.projectId
      ? undefined
      : () => {
          void action({ kind: 'promoteFolder', commandId: crypto.randomUUID(), folder: row.workspace })
        },
    onDelete: () => setDeleting(row)
  })
  const selectedSummary = snapshot?.sessions.find((row) => row.id === selected)
  const currentProject = allProjects.find((project) => project.id === draftProjectId)
  const answer = async (requestId: string, optionId: string) => {
    if (!session) return
    try {
      const receipt = await dispatch({
        kind: 'answerRequest',
        commandId: crypto.randomUUID(),
        sessionId: session.id,
        requestId,
        optionId
      })
      if (!receipt.accepted) setError(receipt.error ?? 'Answer was rejected')
    } catch (error) {
      setError(String(error))
    }
  }
  const acknowledgeVersion = async () => {
    if (!versionWarning) return
    try {
      const receipt = await dispatch({
        kind: 'acknowledgeVersion',
        commandId: crypto.randomUUID(),
        providerInstance: 'default',
        version: versionWarning
      })
      if (!receipt.accepted) setError(receipt.error ?? 'Version acknowledgement was rejected')
    } catch (error) {
      setError(String(error))
    }
  }
  const continuationReason = selected
    ? snapshot?.sessions.find((row) => row.id === selected)?.continuationUnavailableReason
    : undefined
  const unavailable = !snapshot
    ? 'Connecting to the engine…'
    : storageError
      ? 'History is unavailable'
      : recoveryError
        ? recoveryError
        : selectionPending
          ? 'Switching session…'
          : configurePending
            ? 'Updating workspace…'
            : sending
              ? 'Sending…'
              : versionBlocked
                ? 'Acknowledge the untested Codex version before sending'
                : selected && !session
                  ? 'Loading Session…'
                  : selected && continuationReason
                    ? continuationReason
                    : active
                      ? 'Wait for this Turn to finish, or stop it'
                      : !selected && setup && (!setup.selection || setup.checking || setup.error)
                        ? 'Complete provider setup before sending'
                        : !selected && setup && !workspaceDraft.checked
                          ? 'Check Codex for the selected workspace before sending'
                          : undefined

  return (
    <AppShell
      className="h-dvh"
      sidebarCollapsed={collapsed}
      onSidebarCollapsedChange={setCollapsed}
      sidebar={
        <SessionSidebar
          projects={allProjects}
          sessions={allSessions}
          selected={selected}
          renaming={renaming}
          onRenameDone={() => setRenaming(undefined)}
          onSelect={(id) => {
            void select(id)
          }}
          onNew={(project) => {
            void openDraft(project)
          }}
          sessionActions={sessionActions}
          onCommand={action}
        />
      }
      titlebarActions={
        <>
          {selectedSummary ? (
            <DropdownMenu modal={false}>
              <DropdownMenuTrigger asChild>
                <Button variant="ghost" size="icon-sm" aria-label="More actions">
                  <Ellipsis />
                </Button>
              </DropdownMenuTrigger>
              <DropdownMenuContent align="end">
                <SessionDropdownMenuItems
                  view={{ pinned: selectedSummary.pinned, unread: selectedSummary.unread }}
                  actions={sessionActions(selectedSummary)}
                />
              </DropdownMenuContent>
            </DropdownMenu>
          ) : null}
          <Button
            variant="ghost"
            size="xs"
            onClick={() => void quitApp().catch((error: unknown) => setError(String(error)))}
          >
            Quit Sphyrna
          </Button>
        </>
      }
      statusBar={
        <StatusBar>
          <span>
            {setup ? 'Codex · Local history · Disk changes remain' : 'Scripted fake provider · Local history'}
          </span>
        </StatusBar>
      }
    >
      <>
        <DeleteSessionDialog
          open={!!deleting}
          onOpenChange={(open) => {
            if (!open) setDeleting(undefined)
          }}
          title={deleting?.title ?? ''}
          onConfirm={() => {
            if (deleting) void action({ kind: 'deleteSession', commandId: crypto.randomUUID(), sessionId: deleting.id })
          }}
        />
        <SessionView
          timeline={
            <>
              <span data-engine-ready={snapshot ? 'true' : 'false'} />
              {storageError ? (
                <div data-slot="storage-error">
                  <TonedNotice
                    notice={{
                      tone: 'error',
                      title: 'History unavailable',
                      body: `${storageError} · ${snapshot?.storage?.path}`
                    }}
                  />
                </div>
              ) : null}
              {recoveryError ? (
                <div data-slot="runtime-recovery-error">
                  <TonedNotice notice={{ tone: 'error', title: 'Runtime recovery', body: recoveryError }} />
                </div>
              ) : null}
              {versionWarning ? (
                <div data-slot="version-warning" className="flex flex-col gap-2">
                  <PlainNotice>
                    Codex {versionWarning} has not been tested with this app. Compatibility is unverified.
                  </PlainNotice>
                  {versionBlocked ? (
                    <Button variant="outline" onClick={() => void acknowledgeVersion()}>
                      Use this version for this app run
                    </Button>
                  ) : (
                    <PlainNotice>Acknowledged for this app run.</PlainNotice>
                  )}
                </div>
              ) : null}
              {!storageError && !selected && setup ? (
                <>
                  <ProjectPicker
                    projects={allProjects.map(projectView)}
                    location={
                      currentProject
                        ? { kind: 'project', project: projectView(currentProject) }
                        : { kind: 'folder', path: workspace || 'Choose a folder' }
                    }
                    onProjectChange={(id) => {
                      const project = allProjects.find((candidate) => candidate.id === id)
                      if (project) void chooseTarget(project.root, id)
                    }}
                    recentFolders={recentFolders(allSessions)}
                    onRecentFolder={(path) => {
                      void chooseTarget(path, null)
                    }}
                    onChooseFolder={() => {
                      void chooseWorkspace()
                        .then((path) => {
                          if (path) void chooseTarget(path, null)
                        })
                        .catch((error: unknown) => setError(String(error)))
                    }}
                    onAddProject={() => {
                      void addProject()
                    }}
                  />
                  <ProviderSetup
                    view={providerSetup(setup)}
                    workspace={workspace}
                    onWorkspaceChange={(value) => {
                      desiredProjectId.current = null
                      setDraftProjectId(null)
                      setWorkspaceDraft({ value, checked: false })
                    }}
                    onBrowse={() =>
                      void chooseWorkspace()
                        .then((path) => {
                          if (path) {
                            void chooseTarget(path, null)
                          }
                        })
                        .catch((error: unknown) => setError(String(error)))
                    }
                    onRefresh={() => void configure()}
                    onModelChange={(model) => void configure(model)}
                    onEffortChange={(effort) => void configure(setup.selection?.model, effort)}
                  />
                </>
              ) : null}
              {!selected && !setup ? (
                <PlainNotice>
                  Send a first message to the scripted fake provider. Completed messages are saved locally.
                </PlainNotice>
              ) : null}
              {session?.turns.map((turn) => {
                const active = turn.status === 'working' || turn.status === 'stopping'
                return (
                  <div key={turn.id} data-session-id={session.id} data-turn-id={turn.id} data-turn-status={turn.status}>
                    <SessionTurn
                      user={session.items
                        .filter((item) => item.turnId === turn.id && item.kind === 'userMessage')
                        .map((item) => (
                          <div key={item.id} data-item-id={item.id}>
                            <UserMessage message={userMessage(item)} />
                          </div>
                        ))}
                      bar={turnBar(turn, now)}
                      work={null}
                      answer={session.items
                        .filter((item) => item.turnId === turn.id && item.kind !== 'userMessage')
                        .map((item) => (
                          <SessionItem
                            key={item.id}
                            id={item.id}
                            source={connection.current!.detailState}
                            active={active}
                          />
                        ))}
                      kept={
                        <>
                          {session.requests
                            .filter((request) => request.turnId === turn.id && request.status !== 'pending')
                            .map((request) => (
                              <div key={request.id} data-request-id={request.id}>
                                <RequestReceipt receipt={requestReceipt(request)} />
                              </div>
                            ))}
                          {!active &&
                          session.items.some(
                            (item) =>
                              item.turnId === turn.id &&
                              !item.completed &&
                              (item.kind === 'assistantMessage' || item.kind === 'reasoning')
                          ) ? (
                            <PlainNotice>Unfinished message content was not saved.</PlainNotice>
                          ) : null}
                          {turn.error ? (
                            <TonedNotice
                              notice={{
                                tone: 'error',
                                title: turn.status === 'interrupted' ? 'Turn interrupted' : 'Turn failed',
                                body: turn.error
                              }}
                            />
                          ) : turn.status === 'interrupted' ? (
                            <PlainNotice>
                              Interrupted. Completed messages are saved; unfinished content is not saved.
                            </PlainNotice>
                          ) : null}
                        </>
                      }
                    />
                  </div>
                )
              })}
              {error ? (
                <TonedNotice notice={{ tone: 'error', title: 'Could not complete the action', body: error }} />
              ) : null}
            </>
          }
          dock={
            !storageError && session?.requests.some((request) => request.status === 'pending') ? (
              <div className="flex max-h-96 flex-col gap-2 overflow-y-auto">
                {session.requests
                  .filter((request) => request.status === 'pending')
                  .map((request) => (
                    <div
                      key={request.id}
                      data-request-id={request.id}
                      data-response-submitted={request.responseSubmitted}
                    >
                      <ApprovalCard
                        request={approvalView(request)}
                        submittingOptionId={request.selectedOption ?? undefined}
                        onChoose={(optionId) => void answer(request.id, optionId)}
                      />
                      {request.selectedOption ? (
                        <PlainNotice>
                          {request.responseSubmitted
                            ? 'Response submitted; waiting for provider resolution.'
                            : 'Submitting response…'}
                        </PlainNotice>
                      ) : null}
                    </div>
                  ))}
              </div>
            ) : undefined
          }
          composer={
            <div className="flex flex-col gap-2">
              <p
                className="truncate px-1 text-xs text-chat-foreground-faint"
                title={session?.workspace ?? setup?.workspace}
              >
                {session?.workspace ?? setup?.workspace ?? ''}
              </p>
              {selected && continuationReason ? (
                <Button
                  variant="ghost"
                  onClick={() => {
                    void openDraft()
                  }}
                >
                  New session
                </Button>
              ) : null}
              <Composer
                draft={draft}
                onDraftChange={setDraft}
                turn={composerTurn(storageError ? undefined : turn)}
                sendMode="send"
                disabledReason={unavailable}
                readOnly={unavailable !== undefined}
                placeholderText={unavailable ?? (selected ? 'Send a message' : 'Send a first message')}
                trailingControls={
                  <span className="text-xs">{turn?.modelSelection.model ?? setup?.selection?.model}</span>
                }
                onSend={() => void send()}
                onStop={() => void stop()}
                autoFocus
              />
            </div>
          }
        />
      </>
    </AppShell>
  )
}
