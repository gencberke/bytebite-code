import { useEffect, useRef, useState } from 'react'
import { AppShell } from '@/components/app-shell/app-shell'
import { Composer } from '@/components/composer/composer'
import { SessionRow } from '@/components/session-list/session-row'
import { SessionSection } from '@/components/session-list/session-list-groups'
import { TimelineItem } from './timeline-item'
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
import type { DevelopmentContext, Snapshot } from '@/generated/contracts'
import { useShortcuts } from '@/lib/use-shortcuts'
import { composerTurn } from './composer-mapping'
import { connectEngine, developmentContext, dispatch, quitApp, chooseWorkspace } from './engine-connection'
import { sessionRow } from './session-list-mapping'
import { turnBar, userMessage } from './timeline-mapping'

export function SessionScreen() {
  const [snapshot, setSnapshot] = useState<Snapshot>()
  const [context, setContext] = useState<DevelopmentContext>()
  const [error, setError] = useState<string>()
  const [draft, setDraft] = useState('')
  const [sending, setSending] = useState(false)
  const [collapsed, setCollapsed] = useState(false)
  const [workspaceDraft, setWorkspaceDraft] = useState({ value: '', checked: true })
  const workspace = workspaceDraft.value
  const storageError = snapshot?.storage?.error
  const setup = snapshot?.setup
  useEffect(() => {
    if (setup) setWorkspaceDraft((current) => (current.checked ? { value: setup.workspace, checked: true } : current))
  }, [setup?.workspace])
  const [now, setNow] = useState(Date.now)
  const submitting = useRef(false)
  const session = snapshot?.sessions[0]
  const turn = session?.turns[0]
  const active = turn?.status === 'working' || turn?.status === 'stopping'

  useEffect(() => {
    void developmentContext()
      .then(setContext)
      .catch((error: unknown) => setError(String(error)))
    return connectEngine(setSnapshot, setError)
  }, [])
  useEffect(() => {
    if (!active) return
    const timer = window.setInterval(() => setNow(Date.now()), 1000)
    return () => window.clearInterval(timer)
  }, [active])
  useShortcuts({ 'toggle-sidebar': () => setCollapsed((value) => !value) })

  const send = async () => {
    if (submitting.current || session || !snapshot || !draft.trim()) return
    submitting.current = true
    setSending(true)
    setError(undefined)
    try {
      const receipt = await dispatch({ kind: 'submitFirstMessage', commandId: crypto.randomUUID(), text: draft })
      if (!receipt.accepted) setError(receipt.error ?? 'Message was rejected')
      else setDraft('')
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
  const unavailable = !snapshot
    ? 'Connecting to the engine…'
    : storageError
      ? 'History is unavailable'
      : sending
        ? 'Sending…'
        : session
          ? 'Only the first message is supported in this development slice'
          : setup && (!setup.selection || setup.checking || setup.error)
            ? 'Complete provider setup before sending'
            : setup && !workspaceDraft.checked
              ? 'Check Codex for the selected workspace before sending'
              : undefined

  return (
    <AppShell
      className="h-dvh"
      sidebarCollapsed={collapsed}
      onSidebarCollapsedChange={setCollapsed}
      sidebar={
        <div className="flex flex-col gap-2 p-1.5">
          <SessionSection label="Sessions" count={snapshot?.sessions.length ?? 0}>
            {session ? (
              <SessionRow session={sessionRow(session)} current />
            ) : (
              <p className="px-2 text-xs text-sidebar-secondary-foreground">No sessions yet</p>
            )}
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
            {context?.setupRequired
              ? 'Codex · Local history · Disk changes remain'
              : 'Walking skeleton · Fake provider · Local history'}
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
            {!storageError && !session && setup ? (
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
            {!session && !setup ? (
              <PlainNotice>
                Send a first message to the scripted fake provider. Completed messages are saved locally.
              </PlainNotice>
            ) : null}
            {session && turn ? (
              <div data-session-id={session.id} data-turn-id={turn.id} data-turn-status={turn.status}>
                <SessionTurn
                  user={session.items
                    .filter((item) => item.kind === 'userMessage')
                    .map((item) => (
                      <div key={item.id} data-item-id={item.id}>
                        <UserMessage message={userMessage(item)} />
                      </div>
                    ))}
                  bar={turnBar(turn, now)}
                  work={null}
                  answer={session.items
                    .filter((item) => item.kind !== 'userMessage' && (item.completed || item.text || item.work))
                    .map((item) => (
                      <div key={item.id} data-item-id={item.id}>
                        <TimelineItem item={item} active={active} />
                      </div>
                    ))}
                  kept={
                    <>
                      {session.requests
                        .filter((request) => request.status !== 'pending')
                        .map((request) => (
                          <div key={request.id} data-request-id={request.id}>
                            <RequestReceipt receipt={requestReceipt(request)} />
                          </div>
                        ))}
                      {!active &&
                      session.items.some(
                        (item) => !item.completed && (item.kind === 'assistantMessage' || item.kind === 'reasoning')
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
            ) : null}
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
            <p className="truncate px-1 text-xs text-chat-foreground-faint" title={context?.workspace}>
              {session?.workspace ?? setup?.workspace ?? context?.workspace ?? 'Connecting to engine…'}
            </p>
            <Composer
              draft={draft}
              onDraftChange={setDraft}
              turn={composerTurn(storageError ? undefined : turn)}
              sendMode="send"
              disabledReason={unavailable}
              readOnly={unavailable !== undefined}
              placeholderText={unavailable ?? 'Send a first message'}
              trailingControls={
                <span className="text-xs">
                  {turn?.modelSelection.model ?? setup?.selection?.model ?? context?.model}
                </span>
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
