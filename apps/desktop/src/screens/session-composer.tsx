import { WindowPresentation } from './window-presentation'
import { PassageActions } from '@/components/side-chat/passage-actions'
import { addSideQuote } from './side-chat-pane'
import { RemoteSessionContext } from '@/components/remote/session-context'
import { useContext, useCallback, useMemo, useSyncExternalStore, type ReactNode } from 'react'
import type { AttachmentPreviewTarget } from '@/app-source/attachment-source'
import type { ProviderState } from '@/app-source/provider-source'
import type { FollowUpBehavior, SettingsSource } from '@/app-source/settings-source'
import type { WorkModes } from '@/app-source/work-control-source'
import { hasSentReviewComments, userMessageOf } from '@/app/sent-message'
import type { SessionController } from '@/app/session-controller'
import { AttachmentFeedback } from '@/components/attachments/attachment-details'
import { AttachmentIntake } from '@/components/attachments/attachment-intake'
import { ReplyQuote } from '@/components/session-timeline/reply-quote'
import { CardComposer } from '@/components/composer/card-composer'
import {
  archivedChangeReason,
  cannotContinue,
  composerBlockText,
  composerReadOnly,
  composerWaiting,
  restoreBeforeSending
} from '@/components/composer/composer-availability'
import { sessionOptionsFixedReason } from '@/components/composer/composer-view'
import { retryQueueAfterStopReason, savingEditReason, steerAfterStopReason } from '@/components/composer/queue-wording'
import { effortLabel } from '@/components/composer/effort-wording'
import { ModelOptionsPicker } from '@/components/composer/model-options-picker'
import { RuntimeModePicker } from '@/components/composer/runtime-mode-picker'
import type { DraftState, TurnOverview } from '@/generated/contracts'
import { attachmentChip, attachmentDetail, queuedAttachmentChip } from './attachment-mapping'
import { ComposerDropOwner } from './composer-drop-owner'
import { composerBlock, composerTurn } from './composer-mapping'
import { providerChoice, providerMark } from './provider-mapping'
import { providerTarget } from './provider-target'
import { skillPills, skillSelection, slashItems, slashMenuView } from './slash-menu-mapping'
import {
  canSteerAttachments,
  canSteerTurn,
  planEffectiveLabel,
  providerWorkMode,
  providerWorkModes
} from './work-control-mapping'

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
export function useFollowUpBehavior(source: SettingsSource | undefined): FollowUpBehavior {
  const settings = useContext(WindowPresentation)?.settings ?? source
  const subscribe = useCallback(
    (listener: () => void) => (settings ? settings.subscribe(listener) : () => {}),
    [settings]
  )
  return useSyncExternalStore(subscribe, () => settings?.read().committed.followUpBehavior ?? 'queue')
}

/**
 * What Enter and Mod+Enter do. While a Turn works, Enter follows the setting and Mod+Enter does
 * the other; a message that cannot steer (unsupported attachments, a Turn that is not steerable) only queues.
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

/** Whether the message that started the last Turn has text or files to write from again. */
function canBringBack(turn: TurnOverview | undefined) {
  const message = userMessageOf(turn)
  if (!message) return false
  return (!!message.text.preview || !!message.attachments?.length) && !hasSentReviewComments(message.text.preview)
}

const noSubscription = () => () => {}

/** The composer of the target in view: its draft, attachments, work modes and model. */
export function ComposerPane({
  controller,
  providers,
  setup,
  storageError,
  onInspect,
  projectDefault,
  autoFocus = true,
  allowQuotes = autoFocus,
  placeholder
}: {
  controller: SessionController
  providers: ProviderState | undefined
  setup: DraftState | null | undefined
  storageError: string | null | undefined
  onInspect: (target: AttachmentPreviewTarget) => void
  projectDefault?: ReactNode
  autoFocus?: boolean
  allowQuotes?: boolean
  placeholder?: string
}) {
  const view = useSyncExternalStore(controller.composerView.subscribe, controller.composerView.read)
  useSyncExternalStore(controller.composer.subscribeTarget, controller.composer.readTarget)
  const { selected, session, turn, work: control, configuring } = view
  const remote = useContext(RemoteSessionContext)
  const unavailable =
    remote &&
    (!remote.peer.scopes.includes('operate')
      ? 'This device has read-only access.'
      : !remote.peer.online
        ? 'Reconnecting to ' + remote.peer.label + '…'
        : !selected && !setup
          ? 'Choose a project on the computer first.'
          : undefined)
  const { configure, openDraft, stop, setDraft } = controller
  const composerStatus = controller.composerStatus
  // A queued message being edited takes the box; the Session's own draft waits untouched.
  const edit = controller.composer.editing()
  const draft = edit ? edit.text : (controller.composer.readDraft() ?? '')
  const { instanceId, instance, provider } = providerTarget(controller, providers, selected, session, setup)
  const workSource = controller.source.workControl
  const controlModes = selected
    ? workSource?.configure
      ? control?.next
      : undefined
    : workSource?.configureDraft
      ? view.workDraft
      : undefined
  const modeCatalog = selected ? control?.catalog : view.workDraftCatalog
  const targetModels = selected ? control : view.draftModels
  const permission = targetModels?.permission
  const acceptsFiles = !remote || !!targetModels?.supportsAttachments
  const configureModes = (patch: Partial<WorkModes>) =>
    selected
      ? controller.configureWork(patch)
      : workSource?.configureDraft &&
        void controller.workAction(() => workSource.configureDraft!(patch, controller.commandId()))
  const turnState = view.stopRequested ? 'stopping' : composerTurn(turn)
  const queueMode = !!control && (turnState !== 'idle' || control.queue.length > 0)
  const followUp = useFollowUpBehavior(controller.source.settings)
  const attached = controller.draftAttachments
  // The provider's own commands and Skills for this instance and folder (GEN-75).
  const providerSource = controller.source.providers
  // In an existing worktree, New session lists the worktree folder's own commands and Skills.
  const workspace = selected ? session?.workspace : (setup?.launchWorkspace ?? setup?.workspace)
  const readMentions = controller.source.readWorkspaceMentions
  const fileMentions = useMemo(
    () =>
      readMentions ? { load: workspace ? () => readMentions(selected ?? null, workspace) : undefined } : undefined,
    [readMentions, selected, workspace]
  )
  // Only this composer's own catalog: another folder's list changing renders nothing here.
  const readOwnCatalog = useCallback(
    () =>
      providerSource
        ?.readCommandCatalogs?.()
        .find((entry) => entry.providerInstance === instanceId && entry.workspace === workspace),
    [providerSource, instanceId, workspace]
  )
  const commandCatalog = useSyncExternalStore(
    providerSource?.subscribeCommandCatalogs ?? noSubscription,
    readOwnCatalog
  )
  const readCatalog = useCallback(
    (force: boolean) => {
      if (!instanceId || !workspace || !providerSource?.readCommandCatalog) return
      void providerSource.readCommandCatalog(instanceId, workspace, force).catch(() => undefined)
    },
    [providerSource, instanceId, workspace]
  )
  const menuItems = useMemo(() => slashItems(commandCatalog), [commandCatalog])
  const slashMenu =
    providerSource?.readCommandCatalog && instanceId && workspace
      ? slashMenuView(
          menuItems,
          commandCatalog,
          provider,
          {
            // Read when the menu opens, never per key: showing a Session or New session starts no
            // provider process, and the engine reads only a missing or old list.
            onOpen: () => readCatalog(false),
            onRetry: () => readCatalog(true),
            onManage:
              controller.source.extensions && controller.paneNavigation?.manageExtensions
                ? (query, noMatch) =>
                    controller.paneNavigation?.manageExtensions?.(
                      instanceId,
                      workspace,
                      query,
                      noMatch && commandCatalog?.state.kind === 'ready' && !commandCatalog.refreshing
                    )
                : undefined
          },
          { instanceId, workspace },
          providerSource.unavailableReason(instanceId)
        )
      : undefined
  // A queued message being edited shows and changes its own Skills.
  const draftSkills = edit ? edit.skills : controller.composer.readSkills()
  // Keep a same-Turn retry on its own shortcut, including when Stop temporarily blocks it.
  const retrySteer = turn && controller.composer.steerRetry(turn.id)
  const restoredSteer = controller.composer.restoredAttachmentCount('steer')
  const restoredQueue = controller.composer.restoredAttachmentCount('queue')
  const restoredSend = controller.composer.restoredAttachmentCount('send')
  const restoredMode = restoredSteer ? 'steer' : restoredQueue ? 'queue' : restoredSend ? 'send' : undefined
  const attachmentRefusal = restoredMode ? undefined : controller.composer.restoredAttachmentRefusal()
  const steerShortcut =
    !restoredMode &&
    canSteerAttachments(control, attached) &&
    !!workSource?.steerCommand &&
    ((!!retrySteer && turnState !== 'idle') || (turnState === 'working' && canSteerTurn(control, turn)))
  const followUpKeys = followUpModes(followUp, queueMode, steerShortcut)
  const queueRetry = controller.composer.queueRetry()
  // A retry must repeat its original payload. A pre-Stop Queue cannot acquire
  // the current hold without becoming a different command.
  const queueReason = !queueRetry
    ? control?.selectionReason
    : turnState === 'stopping' && queueRetry.stoppingTurnId !== turn?.id
      ? retryQueueAfterStopReason
      : undefined
  // Resolve receipt retries before applying the reasons a new action cannot start.
  const primaryRetry = retrySteer && !retrySteer.viaAlternate ? 'steer' : controller.composer.retryPrimaryMode()
  const sendMode = edit ? 'save' : (restoredMode ?? primaryRetry ?? followUpKeys.sendMode)
  const alternate = retrySteer?.viaAlternate
    ? 'steer'
    : (followUpKeys.alternateMode ?? (queueRetry?.viaAlternate ? 'queue' : undefined))
  const alternateMode = !edit && !restoredMode && alternate !== sendMode ? alternate : undefined
  const block = shownBlock(view.block, !!control, queueMode)
  // An archived Session is read until restored: nothing can be attached and its mode and model stay as they are.
  const archived = !!session?.archive || restoreBeforeSending(block)
  const selection = control?.next.selection ?? (selected ? session?.latestModelSelection : setup?.selection)
  const catalog =
    control?.models ??
    view.draftModels?.models ??
    (controller.source.providers ? (instance?.models ?? []) : (setup?.availability?.models ?? []))
  const selectedModel = catalog.find((model) => model.id === selection?.model)
  // OpenCode can report efforts after the first Turn. A null selection still runs at the model's default.
  const effort = selection?.effort ?? (instance?.catalogStale ? undefined : selectedModel?.defaultEffort)
  const models = catalog.map((model) => ({
    id: model.id,
    label: model.label,
    effortLevels: model.efforts.map((id) => ({ id, label: effortLabel(id) }))
  }))
  // The harness is picked beside the models (GEN-192): any on New session, only its own once started (D-6).
  const remoteHarness = !selected ? view.draftModels?.harness : undefined
  const harness =
    providers && providerSource && instanceId
      ? {
          // The locked rail shows only its own mark but needs account names to distinguish duplicates.
          instances: providers.instances.map((entry) => providerChoice(entry, providerSource)),
          instanceId,
          onChange: selected
            ? undefined
            : (id: string) => void controller.workAction(() => providerSource.select(id, controller.commandId()))
        }
      : remoteHarness
        ? {
            ...remoteHarness,
            instances: remoteHarness.instances.map((entry) => ({ ...entry, provider: providerMark(entry.provider) }))
          }
        : undefined
  const attachmentSource = controller.source.attachments
  const native = controller.composer.native
  const attachmentTarget = controller.attachmentTarget
  const attachmentReason = controller.attachmentBlockReason
  // One card: the work mode's glyph and the model in its foot (owner, 2026-12-03). New session names
  // its place in the headline; an open Session's folder, branch and context are in its details.
  const composerContent = (
    <CardComposer
      draft={draft}
      sessionReferences
      canDropSession={() =>
        !controller.read().selectionPending &&
        !controller.composerStatus.sending &&
        controller.composer.editing() === edit &&
        (edit ? edit.text : (controller.composer.readDraft() ?? '')) === draft &&
        controller.read().selected === selected
      }
      placeholder={placeholder}
      attachments={
        edit
          ? edit.attachments.map((item) =>
              queuedAttachmentChip(
                item,
                item.kind === 'image'
                  ? native?.savedThumbnail?.({
                      kind: 'queue',
                      sessionId: edit.sessionId,
                      queuedMessageId: edit.messageId,
                      attachmentId: item.id
                    })
                  : undefined
              )
            )
          : attached.map(attachmentChip)
      }
      allowPendingAttachments={!!native}
      onAttach={native && acceptsFiles && !archived && !edit ? () => void controller.composer.pick() : undefined}
      attachDisabled={composerStatus.sending}
      onRemoveAttachment={
        archived
          ? undefined
          : edit
            ? edit.saving
              ? undefined
              : controller.composer.removeEditAttachment
            : attachmentSource && !composerStatus.sending
              ? controller.removeAttachment
              : undefined
      }
      onInspectAttachment={
        native
          ? (attachmentId) =>
              onInspect(
                edit
                  ? { kind: 'queue', sessionId: edit.sessionId, queuedMessageId: edit.messageId, attachmentId }
                  : { kind: 'draft', target: attachmentTarget, attachmentId }
              )
          : undefined
      }
      attachmentFeedback={
        !edit && !archived && (attachmentSource || attachmentRefusal) ? (
          <AttachmentFeedback
            items={attached.map(attachmentDetail)}
            reason={composerStatus.error ? attachmentReason : (attachmentRefusal ?? attachmentReason)}
            onRetry={controller.retryAttachment}
          />
        ) : undefined
      }
      onDraftChange={edit ? controller.composer.setEditText : setDraft}
      fileMentions={archived ? undefined : fileMentions}
      slashMenu={archived ? undefined : slashMenu}
      onChooseSlashItem={(item) => {
        const skill = item.kind === 'skill' && commandCatalog ? skillSelection(commandCatalog, item) : undefined
        if (skill) controller.composer.addSkill(skill)
      }}
      comments={controller.composer.readComments()}
      onEditQuote={
        selected && !archived && !composerStatus.sending && !composerReadOnly(block)
          ? (entry, comment) =>
              !controller.read().selectionPending && controller.composer.editQuote(selected, entry, comment)
          : undefined
      }
      onRemoveComment={!archived && !composerStatus.sending ? controller.composer.removeComment : undefined}
      skills={skillPills(draftSkills)}
      onRemoveSkill={archived || composerStatus.sending || edit?.saving ? undefined : controller.composer.removeSkill}
      editing={
        edit
          ? {
              id: edit.messageId,
              onCancel: () => controller.composer.cancelEdit({ kind: 'session', id: edit.sessionId })
            }
          : undefined
      }
      turn={storageError || unavailable ? 'idle' : turnState}
      sendMode={sendMode}
      restoredAttachmentCount={edit ? 0 : restoredSteer || restoredQueue || restoredSend}
      alternateMode={alternateMode}
      onBringBack={canBringBack(turn) ? () => void controller.bringBackMessage() : undefined}
      interrupted={turn?.status === 'interrupted' && !queueMode}
      modeDisabledReasons={{
        queue: queueReason,
        steer: turnState === 'stopping' ? steerAfterStopReason : undefined
      }}
      disabledReason={
        unavailable
          ? unavailable
          : edit?.saving
            ? savingEditReason
            : configuring
              ? composerBlockText({ kind: 'updating-settings' })
              : block
                ? composerBlockText(block)
                : edit
                  ? undefined
                  : (attachmentRefusal ?? attachmentReason)
      }
      readOnly={archived || !!unavailable || composerReadOnly(block)}
      pending={edit?.saving || composerWaiting(block)}
      onStartNewSession={
        !unavailable && cannotContinue(block)
          ? () => {
              void openDraft()
            }
          : undefined
      }
      onRestore={
        archived && controller.source.sessionArchive
          ? () => {
              void controller.restoreSelected()
            }
          : undefined
      }
      workMode={
        controlModes?.runtimeMode && controlModes.interactionMode && modeCatalog ? (
          // Plan has no control of its own (D-60). A Session saved in Plan shows it here, and
          // choosing any permission leaves it.
          <RuntimeModePicker
            disabled={configuring || archived}
            modes={providerWorkModes(modeCatalog)}
            effectiveLabel={controlModes.interactionMode === 'plan' ? planEffectiveLabel(modeCatalog) : undefined}
            modeId={controlModes.runtimeMode}
            onModeChange={(runtimeMode) => configureModes({ runtimeMode, interactionMode: 'default' })}
          />
        ) : permission ? (
          <RuntimeModePicker modes={[providerWorkMode(permission)]} modeId={permission.id} />
        ) : undefined
      }
      model={
        selection || harness ? (
          <ModelOptionsPicker
            provider={providerMark(provider)}
            harness={harness}
            projectDefault={!selected && !configuring ? projectDefault : undefined}
            align="start"
            models={models}
            modelId={selection?.model ?? ''}
            effort={effort ? { valueId: effort, defaultId: selectedModel?.defaultEffort ?? effort } : undefined}
            options={[]}
            disabledReason={
              archived
                ? archivedChangeReason
                : (control?.modelDisabledReason ??
                  view.draftModels?.modelDisabledReason ??
                  (selected && (!workSource?.configure || workSource.canConfigureSelection === false)
                    ? sessionOptionsFixedReason
                    : controller.source.providers && instanceId
                      ? controller.source.providers.unavailableReason(instanceId)
                      : undefined))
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
        ) : undefined
      }
      onSend={(mode) => {
        if (edit) return void controller.composer.saveEdit()
        if (mode === 'save' || unavailable) return
        const field = remote && !autoFocus && draft ? document.activeElement : undefined
        const result = controller.composer.send(mode, turn?.id, {
          viaAlternate: mode === alternateMode,
          stopping: turnState === 'stopping'
        })
        // A refusal keeps the draft. Never blur a new draft or a different field
        // if the user moved on while the host was acknowledging the message.
        if (field && field instanceof HTMLTextAreaElement)
          void result.then(() => {
            if (
              field === document.activeElement &&
              selected === controller.read().selected &&
              !controller.composerStatus.error &&
              !controller.composer.readDraft()
            )
              field.blur()
          })
      }}
      onStop={() => void stop()}
      stopTarget={turn?.id}
      autoFocus={autoFocus}
    />
  )
  const intake = attachmentSource ? (
    <AttachmentIntake
      nativeDragging={composerStatus.dragging}
      onTextPaste={native && acceptsFiles ? controller.composer.pasteText : undefined}
      onFiles={acceptsFiles ? controller.composer.files : undefined}
    >
      {composerContent}
    </AttachmentIntake>
  ) : (
    composerContent
  )
  const content = (
    <>
      {allowQuotes &&
        selected &&
        !edit &&
        !archived &&
        !composerStatus.sending &&
        !composerReadOnly(block) &&
        (controller.sideChats.available ? (
          <PassageActions
            key={selected}
            onAskInChat={(entry) =>
              !controller.read().selectionPending && controller.composer.addComment(selected, entry)
            }
            onAskInSideChat={(quote) => controller.sideChats.open(selected, quote)}
            onAddToMainDraft={(text) => addSideQuote(controller, selected, text)}
          />
        ) : (
          <ReplyQuote
            key={selected}
            save={(entry) => !controller.read().selectionPending && controller.composer.addComment(selected, entry)}
          />
        ))}
      {intake}
    </>
  )
  return native ? (
    <ComposerDropOwner
      listenDrag={controller.composer.listenDrag}
      accepts={() => acceptsFiles && !archived && !controller.read().selectionPending && !controller.composer.editing()}
    >
      {content}
    </ComposerDropOwner>
  ) : (
    content
  )
}
