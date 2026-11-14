import { defineFixture } from '@/fixtures/define-fixture'
import { providers } from '@/components/session-list/session-list-samples'
import { Composer } from './composer'
import { RuntimeModePicker } from './runtime-mode-picker'
import { InteractionModeToggle } from './interaction-mode-toggle'
import { ModelOptionsPicker } from './model-options-picker'

/** Pending narrow composition; existing composer references remain unchanged. */
export const readOnlyPanel = defineFixture({
  render: () => (
    <div className="w-130 bg-chat-canvas p-3">
      <Composer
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
        leadingControls={
          <>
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
            />
            <InteractionModeToggle planning={false} onPlanningChange={() => {}} />
          </>
        }
        trailingControls={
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
