import { UnconfirmedCommand, type AttachedDraftDispatch, type SessionSource } from '@/app-source/session-source'
import type { Command, CommandReceipt } from '@/generated/contracts'
import { connectEngine, dispatch } from './engine-connection'
import { RealProviders } from './provider-source'
import { createRealConversationSource } from './conversation-source'
import { createRealWorkControlSource } from './work-control-source'
import { realHistoryReader } from './history-reader'
import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import type { AttachmentDragEvent } from '@/app-source/attachment-source'
import { RealAttachments } from './attachment-source'
import { RealWorkspaceChanges } from './workspace-changes-source'
import { RealAppearance } from './appearance-source'
import { RealSidePanels } from './side-panel-source'
import { RealSettings } from './settings-source'
import { RealDiagnostics } from './diagnostics-source'
import { EditorAttempts } from '@/app/editor-attempts'

// The composer's message commands. A failed dispatch leaves their outcome unknown.
const messageCommands = new Set<Command['kind']>([
  'startSession',
  'sendMessage',
  'queueMessage',
  'steerTurn',
  'submitAttachedMessage'
])

export function createRealSessionSource(): SessionSource & { appearance: RealAppearance } {
  let closed = false
  let fixtureFolder: boolean | undefined
  let draftGeneration = 0
  let draftQueue = Promise.resolve()
  const orderDraft = (operation: () => Promise<CommandReceipt>) => {
    const queued = draftQueue.then(operation)
    draftQueue = queued.then(
      () => {},
      () => {}
    )
    return queued
  }
  const send = (command: Command): Promise<CommandReceipt> =>
    closed
      ? Promise.resolve({
          commandId: command.commandId,
          accepted: false,
          sessionId: 'sessionId' in command ? command.sessionId : null,
          turnId: null,
          projectId: null,
          error: 'Session source is closed.'
        })
      : messageCommands.has(command.kind)
        ? dispatch(command).catch((error: unknown) => {
            throw new UnconfirmedCommand(command, error)
          })
        : dispatch(command)
  const submit = (command: Command) => {
    if (
      command.kind === 'configure' ||
      command.kind === 'selectProvider' ||
      (command.kind === 'configureWorkModes' && command.sessionId === null) ||
      command.kind === 'editProviderProfile' ||
      command.kind === 'removeProviderProfile' ||
      command.kind === 'removeProject'
    ) {
      draftGeneration++
      return orderDraft(() => send(command))
    }
    return send(command)
  }
  const captureAttachedDraft = (): AttachedDraftDispatch => {
    const generation = draftGeneration
    return (command, isCurrent) =>
      orderDraft(() => {
        if (generation === draftGeneration && isCurrent()) return send(command)
        return Promise.resolve({
          commandId: command.commandId,
          accepted: false,
          sessionId: null,
          turnId: null,
          projectId: null,
          error: 'The draft changed before its attachments were ready. Send again from the intended draft.'
        })
      })
  }
  const providers = new RealProviders(submit)
  const conversation = createRealConversationSource(submit)
  const workControl = createRealWorkControlSource(submit)
  const workspaceChanges = new RealWorkspaceChanges((sessionId) => invoke('read_workspace_changes', { sessionId }))
  const appearance = new RealAppearance(
    submit,
    () => invoke('read_settings'),
    () => crypto.randomUUID()
  )
  const sidePanels = new RealSidePanels(
    submit,
    () => invoke('read_settings'),
    () => crypto.randomUUID()
  )
  const settings = new RealSettings(
    submit,
    () => invoke('read_settings'),
    () => crypto.randomUUID()
  )
  const diagnostics = new RealDiagnostics(() => invoke('read_local_error_log'))
  const attachments = new RealAttachments(
    {
      pick: () => invoke('pick_attachment_files'),
      listenDrag: (listener) =>
        listen<AttachmentDragEvent>('message-attachment-drop', (event) => listener(event.payload)),
      prepare: (draftSessionId, input) => invoke('prepare_message_attachment', { draftSessionId, input }),
      remove: (draftSessionId, attachmentId) => invoke('remove_draft_attachment', { draftSessionId, attachmentId }),
      readDraft: (draftSessionId, attachmentId) => invoke('read_draft_attachment', { draftSessionId, attachmentId }),
      readMessage: (sessionId, itemId, attachmentId) =>
        invoke('read_message_attachment', { sessionId, itemId, attachmentId }),
      readQueue: (sessionId, queuedMessageId, attachmentId) =>
        invoke('read_queued_attachment', { sessionId, queuedMessageId, attachmentId })
    },
    () => crypto.randomUUID()
  )
  const editor = new EditorAttempts((request) => invoke('open_editor', { request }))
  return {
    appearance,
    attachments,
    diagnostics,
    editor,
    settings,
    sidePanels,
    historyReader: realHistoryReader,
    providers,
    conversation,
    workControl,
    workspaces: {
      managedWorkspace: '',
      get fixtureFolder() {
        return fixtureFolder
      }
    },
    workspaceChanges,
    commandId: () => crypto.randomUUID(),
    submit,
    captureAttachedDraft,
    connect(observer) {
      if (closed) throw new Error('Session source is closed.')
      let loadSettings = true
      const connection = connectEngine(
        (snapshot) => {
          if (loadSettings) {
            loadSettings = false
            void settings.load()
          }
          fixtureFolder ??= Boolean(
            import.meta.env?.VITE_SPHYRNA_ACCEPTANCE === '1' && snapshot.draft?.workspace && !snapshot.draft.projectId
          )
          providers.update(snapshot)
          // Publish only after the observer has adopted the corresponding Session snapshot.
          workControl.update(snapshot, false)
          conversation.snapshot(snapshot)
          workspaceChanges.snapshot(snapshot)
          observer.snapshot(snapshot)
          workControl.publish()
          conversation.publish()
        },
        (event) => {
          if (event.update.kind === 'providerUpdatesChanged') providers.updateMaintenance(event.update.updates)
          settings.event(event)
          appearance.event(event)
          sidePanels.event(event)
          conversation.event(event)
          observer.event(event)
          workspaceChanges.event(event)
        },
        () => {
          loadSettings = true
          void appearance.load()
          void sidePanels.load()
          conversation.resync()
          workspaceChanges.resync()
          observer.resync()
        },
        observer.error
      )
      return {
        // The controller publishes control and its question projection together.
        select: async () => {
          if (!closed) conversation.control(undefined, false)
        },
        control: (value) => conversation.control(value, false),
        close: () => {
          if (closed) return
          closed = true
          connection.close()
          settings.close()
          diagnostics.close()
          editor.close()
          attachments.close()
          providers.close()
          workControl.close()
          conversation.close()
          workspaceChanges.close()
        }
      }
    }
  }
}
