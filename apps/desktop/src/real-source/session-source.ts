import type { SessionSource } from '@/app-source/session-source'
import type { Command, CommandReceipt } from '@/generated/contracts'
import { connectEngine, dispatch } from './engine-connection'
import { RealProviders } from './provider-source'
import { createRealConversationSource } from './conversation-source'
import { createRealWorkControlSource } from './work-control-source'
import { realHistoryReader } from './history-reader'
import { invoke } from '@tauri-apps/api/core'
import { RealWorkspaceChanges } from './workspace-changes-source'
import { RealAppearance } from './appearance-source'
import { RealSidePanels } from './side-panel-source'
import { RealSettings } from './settings-source'
import { RealDiagnostics } from './diagnostics-source'
import { EditorAttempts } from '@/app/editor-attempts'

export function createRealSessionSource(): SessionSource & { appearance: RealAppearance } {
  let closed = false
  let fixtureFolder: boolean | undefined
  const submit = (command: Command): Promise<CommandReceipt> =>
    closed
      ? Promise.resolve({
          commandId: command.commandId,
          accepted: false,
          sessionId: 'sessionId' in command ? command.sessionId : null,
          turnId: null,
          projectId: null,
          error: 'Session source is closed.'
        })
      : dispatch(command)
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
  const editor = new EditorAttempts((request) => invoke('open_editor', { request }))
  return {
    appearance,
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
            import.meta.env?.VITE_SPHYRNA_ACCEPTANCE === '1' && snapshot.setup?.workspace && !snapshot.setup.projectId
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
          providers.close()
          workControl.close()
          conversation.close()
          workspaceChanges.close()
        }
      }
    }
  }
}
