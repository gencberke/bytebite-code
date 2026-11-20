import { useState, type ReactNode } from 'react'
import { ChatFrame } from '@/fixtures/chat-frame'
import { defineFixture } from '@/fixtures/define-fixture'
import { Composer } from './composer'
import type { RuntimeModeView } from './composer-view'
import { InteractionModeToggle } from './interaction-mode-toggle'
import { ModelOptionsPicker } from './model-options-picker'
import { RuntimeModePicker } from './runtime-mode-picker'

// Pending comparisons for the real provider-native controls. Existing approved fixtures stay intact.
const codexModes: RuntimeModeView[] = [
  {
    id: 'read-only',
    label: 'Read only',
    description: 'Inspect without workspace writes; request approval when needed.',
    icon: 'ask'
  },
  {
    id: 'workspace-write',
    label: 'Accept edits',
    description: 'Work in the workspace and ask when approval is needed.',
    icon: 'edits'
  },
  {
    id: 'full-access',
    label: 'Full access',
    description: 'Work without approval prompts.',
    icon: 'full',
    warning: true
  }
]
const claudeModes: RuntimeModeView[] = [
  { id: 'manual', label: 'Manual', description: 'Ask before actions that require permission.', icon: 'ask' },
  {
    id: 'accept-edits',
    label: 'Accept edits',
    description: 'Accept file edits and ask about other actions.',
    icon: 'edits'
  },
  {
    id: 'full-access',
    label: 'Full access',
    description: 'Skip routine permission prompts; provider restrictions still apply.',
    icon: 'full',
    warning: true
  }
]

function ComposerFrame({ children, menuRoom }: { children: ReactNode; menuRoom?: boolean }) {
  return (
    <ChatFrame>
      {menuRoom ? <div className="h-96" /> : null}
      {children}
    </ChatFrame>
  )
}

function WorkModeComposer({
  provider,
  planning: initialPlanning = false,
  fullAccess = false,
  menuOpen = false,
  mode: initialMode
}: {
  provider: 'codex' | 'claude'
  planning?: boolean
  fullAccess?: boolean
  menuOpen?: boolean
  /** The runtime mode it opens in, when not the provider's first. */
  mode?: string
}) {
  const [draft, setDraft] = useState('')
  const [planning, setPlanning] = useState(initialPlanning)
  const [mode, setMode] = useState(
    initialMode ?? (fullAccess ? 'full-access' : provider === 'codex' ? 'read-only' : 'manual')
  )
  const model = provider === 'codex' ? { id: 'gpt-6-luna', label: 'GPT-6 Luna' } : { id: 'haiku', label: 'Haiku 5.5' }

  return (
    <ComposerFrame menuRoom={menuOpen}>
      <Composer
        draft={draft}
        onDraftChange={setDraft}
        turn="idle"
        sendMode="send"
        onSend={() => {}}
        onStop={() => {}}
        leadingControls={
          <>
            <RuntimeModePicker
              modes={provider === 'codex' ? codexModes : claudeModes}
              modeId={mode}
              effectiveLabel={provider === 'claude' && planning ? 'Plan' : undefined}
              onModeChange={(next) => {
                setMode(next)
                if (provider === 'claude') setPlanning(false)
              }}
              defaultOpen={menuOpen}
            />
            <InteractionModeToggle planning={planning} onPlanningChange={setPlanning} />
          </>
        }
        trailingControls={
          <ModelOptionsPicker
            provider={provider === 'codex' ? { name: 'Codex', mark: 'codex' } : { name: 'Claude', mark: 'claude' }}
            models={[{ ...model, effortLevels: [{ id: 'medium', label: 'Medium' }] }]}
            modelId={model.id}
            effort={{ valueId: 'medium', defaultId: 'medium' }}
            options={[]}
            onModelChange={() => {}}
            onEffortChange={() => {}}
            onFastChange={() => {}}
            onOptionChange={() => {}}
          />
        }
      />
    </ComposerFrame>
  )
}

export const codexPlan = defineFixture({ render: () => <WorkModeComposer provider="codex" planning /> })
export const codexModeMenu = defineFixture({ render: () => <WorkModeComposer provider="codex" planning menuOpen /> })
export const claudePlan = defineFixture({ render: () => <WorkModeComposer provider="claude" planning /> })
export const claudeModeMenu = defineFixture({ render: () => <WorkModeComposer provider="claude" planning menuOpen /> })
export const codexFullAccess = defineFixture({ render: () => <WorkModeComposer provider="codex" fullAccess /> })
export const claudeFullAccess = defineFixture({ render: () => <WorkModeComposer provider="claude" fullAccess /> })

/** An idle Codex Session in the mode a new one starts in, beside the real app's idle composer. */
export const codexIdle = defineFixture({ render: () => <WorkModeComposer provider="codex" mode="workspace-write" /> })
