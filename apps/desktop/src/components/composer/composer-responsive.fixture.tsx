import { defineFixture } from '@/fixtures/define-fixture'
import { providers } from '@/components/session-list/session-list-samples'
import { CardComposer } from './card-composer'
import { RuntimeModePicker } from './runtime-mode-picker'
import { ModelOptionsPicker } from './model-options-picker'
import { ComposerDemo } from './composer-demo'

/** Pending narrow composition; existing composer references remain unchanged. */
export const readOnlyPanel = defineFixture({
  render: () => (
    <div className="w-130 bg-chat-canvas p-3">
      <CardComposer
        draft="Keep this draft after Revert"
        turn="idle"
        sendMode="send"
        readOnly
        disabledReason="This saved Session has no provider conversation reference."
        onDraftChange={() => {}}
        onSend={() => {}}
        onStop={() => {}}
        onAttach={() => {}}
        onStartNewSession={() => {}}
        workMode={
          <RuntimeModePicker
            modes={[
              {
                id: 'workspace-write',
                label: 'Workspace write',
                description: 'Work in the workspace and ask when approval is needed.',
                icon: 'edits'
              }
            ]}
            modeId="workspace-write"
            onModeChange={() => {}}
            iconOnly
          />
        }
        model={
          <ModelOptionsPicker
            provider={providers.codex}
            models={[{ id: 'gpt-6-luna', label: 'GPT-6 Luna', effortLevels: [{ id: 'medium', label: 'Medium' }] }]}
            modelId="gpt-6-luna"
            effort={{ valueId: 'medium', defaultId: 'medium' }}
            options={[]}
            onModelChange={() => {}}
            onEffortChange={() => {}}
            onFastChange={() => {}}
            onOptionChange={() => {}}
          />
        }
      />
    </div>
  )
})

/** What gives way as a side panel narrows the conversation: the mode's label, the effort, then the model's name. */
export const narrowing = defineFixture({
  render: () => (
    <div className="flex flex-col items-start gap-4 bg-chat-canvas p-3">
      {['w-120', 'w-90', 'w-75', 'w-60'].map((width) => (
        <div key={width} className={`${width} px-3`}>
          <ComposerDemo draft="Check edge cases" modeId="full" />
        </div>
      ))}
    </div>
  )
})
