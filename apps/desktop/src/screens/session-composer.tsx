import { useCallback, useSyncExternalStore, type ComponentProps, type ReactNode } from 'react'
import type { AttachmentPreviewTarget } from '@/app-source/attachment-source'
import type { ProviderState } from '@/app-source/provider-source'
import type { FollowUpBehavior, SettingsSource } from '@/app-source/settings-source'
import type { WorkModes } from '@/app-source/work-control-source'
import type { SessionController } from '@/app/session-controller'
import { useWindowFrame } from '@/app/window-frame'
import { AttachmentFeedback } from '@/components/attachments/attachment-details'
import { AttachmentIntake } from '@/components/attachments/attachment-intake'
import { Composer } from '@/components/composer/composer'
import {
  archivedChangeReason,
  cannotContinue,
  composerBlockText,
  composerReadOnly,
  composerWaiting,
  restoreBeforeSending
} from '@/components/composer/composer-availability'
import { ComposerLocation } from '@/components/composer/composer-location'
import { sessionOptionsFixedReason } from '@/components/composer/composer-view'
import { ContextUsageRing } from '@/components/composer/context-usage-ring'
import { FloatingComposer } from '@/components/composer/floating-composer'
import { ModelOptionsPicker } from '@/components/composer/model-options-picker'
import { RuntimeModePicker } from '@/components/composer/runtime-mode-picker'
import type { DraftState } from '@/generated/contracts'
import { attachmentChip, attachmentDetail } from './attachment-mapping'
import { ComposerBranchPicker } from './composer-branch-picker'
import { ComposerDropOwner } from './composer-drop-owner'
import { composerBlock, composerTurn } from './composer-mapping'
import { contextUsageView } from './conversation-mapping'
import { providerChoice, providerMark } from './provider-mapping'
import { providerTarget } from './provider-target'
import { canSteerTurn, planEffectiveLabel, providerWorkModes } from './work-control-mapping'

/**
 * The send block the composer shows. A working Turn with work control queues instead, and so does
 * a finishing one while Enter queues behind waiting entries.
 */
export function shownBlock(sendBlock: Parameters<typeof composerBlock>[0], hasWorkControl: boolean, queueing = false) {
  const queues =
    hasWorkControl && (sendBlock?.kind === 'turn-working' || (sendBlock?.kind === 'turn-finishing' && queueing))
  return queues ? undefined : composerBlock(sendBlock)
}

/** The saved follow-up behavior; a window without settings queues. */
function useFollowUpBehavior(settings: SettingsSource | undefined): FollowUpBehavior {
  const subscribe = useCallback(
    (listener: () => void) => (settings ? settings.subscribe(listener) : () => {}),
    [settings]
  )
  return useSyncExternalStore(subscribe, () => settings?.read().committed.followUpBehavior ?? 'queue')
}

/**
 * What Enter and Mod+Enter do. While a Turn works, Enter follows the setting and Mod+Enter does
 * the other; a message that cannot steer (attachments, a Turn that is not steerable) only queues.
 */
export function followUpModes(
  followUp: FollowUpBehavior,
  queueMode: boolean,
  canSteer: boolean
): { sendMode: 'send' | 'queue' | 'steer'; alternateMode?: 'queue' | 'steer' } {
  if (!canSteer) return { sendMode: queueMode ? 'queue' : 'send' }
  return followUp === 'steer'
    ? { sendMode: 'steer', alternateMode: 'queue' }
    : { sendMode: 'queue', alternateMode: 'steer' }
}

/** The composer of the target in view: its draft, attachments, work modes and model. */
export function ComposerPane({
  controller,
  providers,
  setup,
  storageError,
  onInspect,
  locationControls,
  placeholder
}: {
  controller: SessionController
  providers: ProviderState | undefined
  setup: DraftState | null | undefined
  storageError: string | null | undefined
  onInspect: (target: AttachmentPreviewTarget) => void
  locationControls?: ReactNode
  placeholder?: string
}) {
  const floatingCard = useWindowFrame() === 'floating' && !locationControls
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
  const workingTurn = turn?.status === 'working' || turn?.status === 'stopping'
  const queueMode = !!control && (workingTurn || control.queue.length > 0)
  const followUp = useFollowUpBehavior(controller.source.settings)
  const attached = controller.draftAttachments
  const { sendMode, alternateMode } = followUpModes(
    followUp,
    queueMode,
    !attached.length && !!workSource?.steerCommand && canSteerTurn(control, turn)
  )
  const block = shownBlock(view.block, !!control, queueMode)
  // An archived Session is read until restored: nothing can be attached and its mode and model stay as they are.
  const archived = restoreBeforeSending(block)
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
  const attachmentReason = controller.attachmentBlockReason
  // Plan has no control of its own (D-60). A Session saved in Plan shows it here, and choosing
  // any permission leaves it. The floating composer shows the mode as its glyph alone.
  const workMode =
    controlModes?.runtimeMode && controlModes.interactionMode && modeCatalog ? (
      <RuntimeModePicker
        disabled={configuring || archived}
        modes={providerWorkModes(modeCatalog)}
        effectiveLabel={controlModes.interactionMode === 'plan' ? planEffectiveLabel(modeCatalog) : undefined}
        modeId={controlModes.runtimeMode}
        onModeChange={(runtimeMode) => configureModes({ runtimeMode, interactionMode: 'default' })}
        iconOnly={floatingCard}
      />
    ) : undefined
  const model =
    selection || harness ? (
      <ModelOptionsPicker
        provider={providerMark(provider)}
        harness={harness}
        align={floatingCard ? 'start' : 'end'}
        models={models}
        modelId={selection?.model ?? ''}
        effort={
          selection?.effort
            ? { valueId: selection.effort, defaultId: selectedModel?.defaultEffort ?? selection.effort }
            : undefined
        }
        options={[]}
        disabledReason={
          archived
            ? archivedChangeReason
            : selected && (!workSource?.configure || workSource.canConfigureSelection === false)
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
    ) : null
  const composer = {
    draft,
    placeholder,
    attachments: attached.map(attachmentChip),
    allowPendingAttachments: !!native,
    onAttach: native && !archived ? () => void controller.composer.pick() : undefined,
    onRemoveAttachment:
      attachmentSource && !composerStatus.sending && !archived ? controller.removeAttachment : undefined,
    onInspectAttachment: native
      ? (attachmentId: string) => onInspect({ kind: 'draft', target: attachmentTarget, attachmentId })
      : undefined,
    attachmentFeedback: attachmentSource ? (
      <AttachmentFeedback
        items={attached.map(attachmentDetail)}
        reason={attachmentReason}
        onRetry={controller.retryAttachment}
      />
    ) : undefined,
    onDraftChange: setDraft,
    turn: !storageError && view.stopRequested ? 'stopping' : composerTurn(storageError ? undefined : turn),
    sendMode,
    alternateMode,
    disabledReason: configuring
      ? composerBlockText({ kind: 'updating-settings' })
      : block
        ? composerBlockText(block)
        : (attachmentReason ?? (queueMode ? control?.selectionReason : undefined)),
    readOnly: composerReadOnly(block),
    pending: composerWaiting(block),
    onStartNewSession: cannotContinue(block)
      ? () => {
          void openDraft()
        }
      : undefined,
    onRestore:
      archived && controller.source.sessionArchive
        ? () => {
            void controller.restoreSelected()
          }
        : undefined,
    onSend: (mode, modifiedEnter) => {
      // A pending Steer can temporarily remove the steer action while the same Turn submits it;
      // the key that steers under the setting retries it.
      const steerKey = followUp === 'steer' ? !modifiedEnter : modifiedEnter
      if (steerKey && turn?.status === 'working' && controller.composer.canRetrySteer(turn.id))
        return void send('steer', turn.id)
      // A receipt can be missing even as the accepted command changes the live Send/Queue mode.
      void send(mode === sendMode ? (controller.composer.retryPrimaryMode() ?? mode) : mode, turn?.id)
    },
    onStop: () => void stop(),
    autoFocus: true
  } satisfies Omit<ComponentProps<typeof FloatingComposer>, 'model' | 'workMode'>
  // The floating composer is one card with its controls in a foot row: the work mode and the model.
  // The Session's folder, branch and context are on its detail cards there, not here. New session
  // keeps its location controls in today's arrangement until its headline is drawn (GEN-290, step 2).
  const composerContent = floatingCard ? (
    <FloatingComposer {...composer} workMode={workMode} model={model} />
  ) : (
    <Composer
      {...composer}
      locationControls={
        locationControls ??
        (session?.workspace ? (
          <ComposerLocation
            workspace={session.workspace}
            projectName={projectName}
            checkoutControl={
              view.checkout ? (
                <ComposerBranchPicker
                  controller={controller}
                  target={{ kind: 'session', sessionId: session.id }}
                  checkout={view.checkout}
                  working={workingTurn}
                />
              ) : undefined
            }
          />
        ) : null)
      }
      leadingControls={workMode}
      trailingControls={
        model || contextUsage ? (
          <>
            {model}
            {contextUsage ? <ContextUsageRing usage={contextUsage} showPercentage /> : null}
          </>
        ) : undefined
      }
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
    <ComposerDropOwner
      listenDrag={controller.composer.listenDrag}
      accepts={() => !archived && !controller.read().selectionPending}
    >
      {intake}
    </ComposerDropOwner>
  ) : (
    intake
  )
}
