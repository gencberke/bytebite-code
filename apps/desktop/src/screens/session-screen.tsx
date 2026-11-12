import { useEffect, useRef, useState } from 'react'
import { AppShell } from '@/components/app-shell/app-shell'
import { Composer } from '@/components/composer/composer'
import { SessionRow } from '@/components/session-list/session-row'
import { SessionSection } from '@/components/session-list/session-list-groups'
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
import type { SessionDetail, Snapshot } from '@/generated/contracts'
import { useShortcuts } from '@/lib/use-shortcuts'
import { composerTurn } from './composer-mapping'
import { connectEngine, dispatch, quitApp, chooseWorkspace } from './engine-connection'
import { sessionRow } from './session-list-mapping'
import { turnBar, userMessage } from './timeline-mapping'

export function SessionScreen() {
  const [snapshot, setSnapshot] = useState<Snapshot>()
  const [detail, setDetail] = useState<SessionDetail>()
  const [selected, setSelected] = useState<string>()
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
  const [now, setNow] = useState(Date.now)
  const submitting = useRef(false)
  const session = detail?.session
  const turn = session?.turns.at(-1)
  const active = turn?.status === 'working' || turn?.status === 'stopping'

  useEffect(() => {
    connection.current = connectEngine(setSnapshot, setDetail, setError)
    return () => connection.current?.close()
  }, [])
  const select = (id?: string) => {
    setSelected(id)
    setError(undefined)
    void connection.current?.select(id)
  }
  useEffect(() => {
    if (!active) return
    const timer = window.setInterval(() => setNow(Date.now()), 1000)
    return () => window.clearInterval(timer)
  }, [active])
  useShortcuts({ 'toggle-sidebar': () => setCollapsed((value) => !value) })

  const send = async () => {
    if (submitting.current || active || !snapshot || !draft.trim()) return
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
        select(receipt.sessionId ?? undefined)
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
  const configure = async (model: string | null = null, effort: string | null = null, path = workspace) => {
    try {
      const receipt = await dispatch({
        kind: 'configure',
        commandId: crypto.randomUUID(),
        workspace: path,
        model,
        effort
      })
      setError(receipt.accepted ? undefined : (receipt.error ?? 'Setup was rejected'))
      if (receipt.accepted) setWorkspaceDraft((current) => ({ ...current, checked: current.value === path }))
    } catch (error) {
      setError(String(error))
    }
  }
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
        <div className="flex flex-col gap-2 p-1.5">
          <Button variant="ghost" onClick={() => select()} data-current={!selected}>
            New session
          </Button>
          <SessionSection label="Sessions" count={snapshot?.sessions.length ?? 0}>
            {snapshot?.sessions.map((row) => (
              <div
                key={row.id}
                data-session-row-id={row.id}
                data-session-state={row.pendingRequests ? 'needs-approval' : row.latestTurnStatus}
              >
                <SessionRow session={sessionRow(row)} current={selected === row.id} onSelect={() => select(row.id)} />
              </div>
            ))}
            {!snapshot?.sessions.length ? (
              <p className="px-2 text-xs text-sidebar-secondary-foreground">No sessions yet</p>
            ) : null}
          </SessionSection>
        </div>
      }
      titlebarActions={
        <Button
          variant="ghost"
          size="xs"
          onClick={() => void quitApp().catch((error: unknown) => setError(String(error)))}
        >
          Quit Sphyrna
        </Button>
      }
      statusBar={
        <StatusBar>
          <span>
            {setup ? 'Codex · Local history · Disk changes remain' : 'Scripted fake provider · Local history'}
          </span>
        </StatusBar>
      }
    >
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
              <ProviderSetup
                view={providerSetup(setup)}
                workspace={workspace}
                onWorkspaceChange={(value) => setWorkspaceDraft({ value, checked: false })}
                onBrowse={() =>
                  void chooseWorkspace()
                    .then((path) => {
                      if (path) {
                        setWorkspaceDraft({ value: path, checked: false })
                        void configure(null, null, path)
                      }
                    })
                    .catch((error: unknown) => setError(String(error)))
                }
                onRefresh={() => void configure()}
                onModelChange={(model) => void configure(model)}
                onEffortChange={(effort) => void configure(setup.selection?.model, effort)}
              />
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
              <Button variant="ghost" onClick={() => select()}>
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
    </AppShell>
  )
}
