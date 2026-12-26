import { useState, type ReactNode } from 'react'
import { ChatFrame } from '@/fixtures/chat-frame'
import { defineFixture } from '@/fixtures/define-fixture'
import { CardComposer } from './card-composer'
import type { RuntimeModeView } from './composer-view'
import { ModelOptionsPicker } from './model-options-picker'
import { RuntimeModePicker } from './runtime-mode-picker'

import { fallbackRuntimeModes } from './work-mode-wording'

const openCodeModes = fallbackRuntimeModes
const codexModes: RuntimeModeView[] = [
  ...openCodeModes.slice(0, 2),
  { id: 'auto', label: 'Auto', description: 'Let the provider review actions. You may still be asked.', icon: 'auto' },
  ...openCodeModes.slice(2)
]
const claudeModes = codexModes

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
  planSaved = false,
  fullAccess = false,
  menuOpen = false,
  mode: initialMode
}: {
  provider: 'codex' | 'claude' | 'opencode'
  /** A Session saved in Plan before the Plan control was removed (D-60). */
  planSaved?: boolean
  fullAccess?: boolean
  menuOpen?: boolean
  /** The runtime mode it opens in, when not the provider's first. */
  mode?: string
}) {
  const [draft, setDraft] = useState('')
  const [planning, setPlanning] = useState(planSaved)
  const [mode, setMode] = useState(
    initialMode ??
      (fullAccess || provider === 'opencode' ? 'full-access' : provider === 'codex' ? 'read-only' : 'manual')
  )
  const model =
    provider === 'codex'
      ? { id: 'gpt-6-luna', label: 'GPT-6 Luna' }
      : provider === 'opencode'
        ? { id: 'opencode/deepseek-v4.1-flash-free', label: 'opencode/deepseek-v4.1-flash-free' }
        : { id: 'haiku', label: 'Haiku 5.5' }
  const effort = provider === 'opencode' ? { id: 'low', label: 'Low' } : { id: 'medium', label: 'Medium' }
  const modes = provider === 'codex' ? codexModes : provider === 'opencode' ? openCodeModes : claudeModes
  const mark =
    provider === 'codex'
      ? { name: 'Codex', mark: 'codex' as const }
      : provider === 'opencode'
        ? { name: 'OpenCode', mark: 'opencode' as const }
        : { name: 'Claude', mark: 'claude' as const }

  return (
    <ComposerFrame menuRoom={menuOpen}>
      <CardComposer
        draft={draft}
        onDraftChange={setDraft}
        turn="idle"
        sendMode="send"
        onSend={() => {}}
        onStop={() => {}}
        workMode={
          <RuntimeModePicker
            modes={modes}
            modeId={mode}
            effectiveLabel={planning ? 'Plan' : undefined}
            onModeChange={(next) => {
              setMode(next)
              setPlanning(false)
            }}
            defaultOpen={menuOpen}
            iconOnly
          />
        }
        model={
          <ModelOptionsPicker
            provider={mark}
            models={[{ ...model, effortLevels: [effort] }]}
            modelId={model.id}
            effort={{ valueId: effort.id, defaultId: effort.id }}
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

export const codexModeMenu = defineFixture({ render: () => <WorkModeComposer provider="codex" menuOpen /> })
export const claudeModeMenu = defineFixture({ render: () => <WorkModeComposer provider="claude" menuOpen /> })
/** A Session saved in Plan: the permission names Plan, and choosing any permission leaves it. */
export const codexPlanSaved = defineFixture({ render: () => <WorkModeComposer provider="codex" planSaved menuOpen /> })
export const claudePlanSaved = defineFixture({
  render: () => <WorkModeComposer provider="claude" planSaved menuOpen />
})
export const codexFullAccess = defineFixture({ render: () => <WorkModeComposer provider="codex" fullAccess /> })
export const claudeFullAccess = defineFixture({ render: () => <WorkModeComposer provider="claude" fullAccess /> })

/** An idle Codex Session in the mode a new one starts in, beside the real app's idle composer. */
export const codexIdle = defineFixture({ render: () => <WorkModeComposer provider="codex" mode="manual" /> })

/** OpenCode permission menu (pending, GEN-306). */
export const openCodeModeMenu = defineFixture({ render: () => <WorkModeComposer provider="opencode" menuOpen /> })
/** An idle OpenCode Session: the permission control shows Full access, with no Plan control. */
export const openCodeIdle = defineFixture({ render: () => <WorkModeComposer provider="opencode" /> })
