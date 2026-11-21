import { useSyncExternalStore, type ReactNode } from 'react'
import type { AttachmentPreviewTarget } from '@/app-source/attachment-source'
import type { ProviderState } from '@/app-source/provider-source'
import type { WorkModes } from '@/app-source/work-control-source'
import type { SessionController } from '@/app/session-controller'
import { AttachmentFeedback } from '@/components/attachments/attachment-details'
import { AttachmentIntake } from '@/components/attachments/attachment-intake'
import { Composer } from '@/components/composer/composer'
import { cannotContinue, composerBlockText, composerReadOnly } from '@/components/composer/composer-availability'
import { ComposerLocation } from '@/components/composer/composer-location'
import { sessionOptionsFixedReason } from '@/components/composer/composer-view'
import { ContextUsageRing } from '@/components/composer/context-usage-ring'
import { InteractionModeToggle } from '@/components/composer/interaction-mode-toggle'
import { ModelOptionsPicker } from '@/components/composer/model-options-picker'
import { RuntimeModePicker } from '@/components/composer/runtime-mode-picker'
import type { DraftState } from '@/generated/contracts'
import { useShortcuts } from '@/lib/use-shortcuts'
import { attachmentChip, attachmentDetail } from './attachment-mapping'
import { ComposerDropOwner } from './composer-drop-owner'
import { composerBlock, composerTurn } from './composer-mapping'
import { contextUsageView } from './conversation-mapping'
import { providerChoice, providerMark } from './provider-mapping'
import { providerTarget } from './provider-target'
import { canSteerTurn, providerWorkModes } from './work-control-mapping'

/** The send block the composer shows; a working Turn with work control queues instead. */
export function shownBlock(sendBlock: Parameters<typeof composerBlock>[0], hasWorkControl: boolean) {
  return sendBlock?.kind === 'turn-working' && hasWorkControl ? undefined : composerBlock(sendBlock)
}

/** The composer of the target in view: its draft, attachments, work modes and model. */
export function ComposerPane({
  controller,
  providers,
  setup,
  storageError,
  shortcutsEnabled,
  onInspect,
  locationControls,
  placeholder
}: {
  controller: SessionController
  providers: ProviderState | undefined
  setup: DraftState | null | undefined
  storageError: string | null | undefined
  shortcutsEnabled: boolean
  onInspect: (target: AttachmentPreviewTarget) => void
  locationControls?: ReactNode
  placeholder?: string
}) {
  const view = useSyncExternalStore(controller.composerView.subscribe, controller.composerView.read)
  useSyncExternalStore(controller.composer.subscribe, controller.composer.read)
  const { selected, session, turn, work: control, configuring } = view
  const projectName = useSyncExternalStore(
    controller.sidebar.subscribe,
    () => controller.sidebar.read().projects.find((project) => project.id === session?.projectId)?.name
  )
  const { configure, openDraft, send, stop, setDraft } = controller
  const composerStatus = controller.composerStatus
  const draft = controller.composer.readDraft() ?? ''
  const { instanceId, instance, provider } = providerTarget(controller, providers, selected, session, setup)
  const contextUsage = contextUsageView(view.context)
  const workSource = controller.source.workControl
  const controlModes = selected
    ? workSource?.configure
      ? control?.next
      : undefined
    : workSource?.configureDraft
      ? view.workDraft
      : undefined
  const modeCatalog = selected ? control?.catalog : view.workDraftCatalog
  const configureModes = (patch: Partial<WorkModes>) =>
    selected
      ? controller.configureWork(patch)
      : workSource?.configureDraft &&
        void controller.workAction(() => workSource.configureDraft!(patch, controller.commandId()))
  useShortcuts(
    {
      'toggle-plan-mode':
        controlModes?.runtimeMode && controlModes.interactionMode && modeCatalog?.supportsPlan === true && !configuring
          ? () => configureModes({ interactionMode: controlModes.interactionMode === 'plan' ? 'default' : 'plan' })
          : undefined
    },
    shortcutsEnabled
  )
  const workingTurn = turn?.status === 'working' || turn?.status === 'stopping'
  const queueMode = !!control && (workingTurn || control.queue.length > 0)
  const sendMode = queueMode ? 'queue' : 'send'
  const block = shownBlock(view.block, !!control)
  const selection = control?.next.selection ?? (selected ? session?.latestModelSelection : setup?.selection)
  const catalog = controller.source.providers ? (instance?.models ?? []) : (setup?.availability?.models ?? [])
  const selectedModel = catalog.find((model) => model.id === selection?.model)
  const models = catalog.map((model) => ({
    id: model.id,
    label: model.label,
    effortLevels: model.efforts.map((id) => ({ id, label: id.charAt(0).toUpperCase() + id.slice(1) }))
  }))
  // The harness is picked beside the models (GEN-192): any on New session, only its own once started (D-6).
  const providerSource = controller.source.providers
  const harness =
    providers && providerSource && instanceId
      ? {
          instances: providers.instances
            .filter((entry) => !selected || entry.id === instanceId)
            .map((entry) => providerChoice(entry, providerSource)),
          instanceId,
          onChange: selected
            ? undefined
            : (id: string) => void controller.workAction(() => providerSource.select(id, controller.commandId()))
        }
      : undefined
  const attachmentSource = controller.source.attachments
  const native = controller.composer.native
  const attachmentTarget = controller.attachmentTarget
  const attached = controller.draftAttachments
  const attachmentReason = controller.attachmentBlockReason
  const composerContent = (
    <Composer
      draft={draft}
      placeholder={placeholder}
      locationControls={
        locationControls ??
        (session?.workspace ? <ComposerLocation workspace={session.workspace} projectName={projectName} /> : null)
      }
      attachments={attached.map(attachmentChip)}
      allowPendingAttachments={!!native}
      onAttach={native ? () => void controller.composer.pick() : undefined}
      onRemoveAttachment={attachmentSource && !composerStatus.sending ? controller.removeAttachment : undefined}
      onInspectAttachment={
        native ? (attachmentId) => onInspect({ kind: 'draft', target: attachmentTarget, attachmentId }) : undefined
      }
      attachmentFeedback={
        attachmentSource ? (
          <AttachmentFeedback
            items={attached.map(attachmentDetail)}
            reason={attachmentReason}
            onRetry={controller.retryAttachment}
          />
        ) : undefined
      }
      onDraftChange={setDraft}
      turn={composerTurn(storageError ? undefined : turn)}
      sendMode={sendMode}
      alternateMode={!attached.length && workSource?.steer && canSteerTurn(control, turn) ? 'steer' : undefined}
      disabledReason={
        configuring
          ? composerBlockText({ kind: 'updating-settings' })
          : block
            ? composerBlockText(block)
            : (attachmentReason ?? (queueMode ? control?.selectionReason : undefined))
      }
      readOnly={composerReadOnly(block)}
      onStartNewSession={
        cannotContinue(block)
          ? () => {
              void openDraft()
            }
          : undefined
      }
      leadingControls={
        controlModes?.runtimeMode && controlModes.interactionMode && modeCatalog ? (
          <>
            <RuntimeModePicker
              disabled={configuring}
              modes={providerWorkModes(modeCatalog)}
              effectiveLabel={
                controlModes.interactionMode === 'plan' ? (modeCatalog?.planRuntimeLabel ?? undefined) : undefined
              }
              modeId={controlModes.runtimeMode}
              onModeChange={(runtimeMode) =>
                configureModes({
                  runtimeMode,
                  ...(modeCatalog?.planRuntimeLabel ? { interactionMode: 'default' } : {})
                })
              }
            />
            {modeCatalog?.supportsPlan === true ? (
              <InteractionModeToggle
                shortcut="toggle-plan-mode"
                disabled={configuring}
                planning={controlModes.interactionMode === 'plan'}
                onPlanningChange={(planning) => configureModes({ interactionMode: planning ? 'plan' : 'default' })}
              />
            ) : null}
          </>
        ) : undefined
      }
      trailingControls={
        selection || harness || contextUsage ? (
          <>
            {selection || harness ? (
              <ModelOptionsPicker
                provider={providerMark(provider)}
                harness={harness}
                models={models}
                modelId={selection?.model ?? ''}
                effort={
                  selection?.effort
                    ? { valueId: selection.effort, defaultId: selectedModel?.defaultEffort ?? selection.effort }
                    : undefined
                }
                options={[]}
                disabledReason={
                  selected && (!workSource?.configure || workSource.canConfigureSelection === false)
                    ? sessionOptionsFixedReason
                    : controller.source.providers && instanceId
                      ? controller.source.providers.unavailableReason(instanceId)
                      : undefined
                }
                onModelChange={(model) =>
                  control && workSource?.configure && workSource.canConfigureSelection !== false
                    ? controller.configureWork({
                        // No effort: the engine restores the last one used with this model.
                        selection: { ...control.next.selection, model, effort: null }
                      })
                    : configure(model)
                }
                onEffortChange={(effort) =>
                  control && workSource?.configure && workSource.canConfigureSelection !== false
                    ? controller.configureWork({ selection: { ...control.next.selection, effort } })
                    : void configure(setup?.selection?.model, effort)
                }
                onFastChange={() => {}}
                onOptionChange={() => {}}
              />
            ) : null}
            {contextUsage ? <ContextUsageRing usage={contextUsage} showPercentage /> : null}
          </>
        ) : undefined
      }
      onSend={(mode, modifiedEnter) => {
        // A pending Steer can temporarily remove the alternate action while the same Turn submits it.
        if (modifiedEnter && turn?.status === 'working' && controller.composer.canRetrySteer(turn.id))
          return void send('steer', turn.id)
        // A receipt can be missing even as the accepted command changes the live Send/Queue mode.
        void send(mode === sendMode ? (controller.composer.retryPrimaryMode() ?? mode) : mode, turn?.id)
      }}
      onStop={() => void stop()}
      autoFocus
    />
  )
  const intake = attachmentSource ? (
    <AttachmentIntake
      nativeDragging={composerStatus.dragging}
      onTextPaste={native ? controller.composer.pasteText : undefined}
      onFiles={controller.composer.files}
    >
      {composerContent}
    </AttachmentIntake>
  ) : (
    composerContent
  )
  return native ? (
    <ComposerDropOwner listenDrag={controller.composer.listenDrag} accepts={() => !controller.read().selectionPending}>
      {intake}
    </ComposerDropOwner>
  ) : (
    intake
  )
}
