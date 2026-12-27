// An agent proposes an extension, the person decides where it goes. No message is sent.
import { useState } from 'react'
import { CardComposer } from '@/components/composer/card-composer'
import { FixedModelPicker } from '@/components/composer/composer-demo'
import { runtimeModes } from '@/components/composer/composer-samples'
import { RuntimeModePicker } from '@/components/composer/runtime-mode-picker'
import { ProviderMark } from '@/components/session-list/provider-mark'
import { RequestCardFrame } from '@/components/session-requests/request-card-frame'
import { Button } from '@/components/ui/button'
import { ChevronRightMdIcon, PluginIcon } from '@/components/ui/icons'
import { RowButton } from '@/components/ui/row-button'
import { ResourceIcon } from './extension-artwork'
import { profiles, type Profile } from './extension-samples'
import { HarnessPicker, HarnessStatus, Publisher, ScopeChoice, WrittenPlaces } from './shared-harnesses'
import type { SharedInstalls } from './shared-install-state'
import { elevenLabs, list, marks, profileName, type Product, type ProposedChange } from './shared-samples'

export type AgentStep = 'draft' | 'proposal' | 'added' | 'declined' | 'change' | 'changed'
const session = 'Launch video voiceover'

export function SharedAgentDemo({
  step,
  go,

  request,
  change,
  state,
  view
}: {
  step: AgentStep
  go: (step: AgentStep) => void

  request: string
  change?: ProposedChange
  state: SharedInstalls
  view: (product: Product) => void
}) {
  const [draft, type] = useState(request)
  const [asked, ask] = useState(
    request ||
      (change ? 'Turn off Linear in ledger-api.' : 'Add ElevenLabs and record a voiceover for the launch video.')
  )
  const [mode, setMode] = useState('ask')
  const [chosen, pick] = useState<Profile[]>(['codex'])
  const [project, setProject] = useState('')
  const product = change?.product ?? elevenLabs
  const install = state.installs[product.id]
  const failed = marks.filter((mark) => install?.access[mark] === 'failed')
  const effect =
    change?.kind === 'retry'
      ? 'Set it up again in ' + list(failed.map(profileName)) + '. Other harnesses stay as they are.'
      : 'Turn it off in ledger-api. Other projects stay as they are.'
  const ready = install?.access.codex === 'ready'
  return (
    <div className="mx-auto flex h-full min-h-0 w-full max-w-204 flex-col justify-between gap-6 px-4 pt-12 pb-4">
      <div className="flex min-h-0 flex-col gap-6 overflow-y-auto px-2 text-reading text-chat-foreground-strong">
        {step !== 'draft' && (
          <>
            <p className="max-w-4/5 self-end rounded-xl bg-chat-user-surface px-3 py-2">{asked}</p>
            <p>
              {!change
                ? 'ElevenLabs runs an official server for speech and sound effects. It needs your OK before I can add it.'
                : change.kind === 'retry'
                  ? 'The settings file changed while it was being saved. Trying again should work.'
                  : 'I can turn off ' + product.name + ' in ledger-api without affecting your other projects.'}
            </p>
          </>
        )}
        {step === 'declined' && (
          <p>{change ? 'Nothing changed.' : 'I left it out. I can write the script now, ready for you to record.'}</p>
        )}
        {step === 'changed' && (
          <RowButton
            className="surface-inset min-h-14 gap-3 px-3 text-row text-foreground"
            onClick={() => view(product)}
          >
            <ResourceIcon item={product} />
            <span className="flex min-w-0 flex-col">
              <span className="font-medium">{product.name} updated</span>
              <span className="text-muted-foreground">View in Extensions</span>
            </span>
            <ChevronRightMdIcon className="ml-auto size-4 text-muted-foreground" />
          </RowButton>
        )}
        {step === 'added' && install && (
          <>
            <div className="surface-inset text-row text-foreground">
              <RowButton className="min-h-14 gap-3 px-3" onClick={() => view(product)}>
                <ResourceIcon item={product} />
                <span className="flex min-w-0 flex-col">
                  <span className="font-medium">{product.name} added</span>
                  <span className="text-muted-foreground">View in Extensions</span>
                </span>
                <ChevronRightMdIcon className="ml-auto size-4 text-muted-foreground" />
              </RowButton>
              <div className="px-3 pb-1">
                {profiles
                  .filter((p) => install.access[p.mark] && install.access[p.mark] !== 'off')
                  .map((p) => (
                    <div key={p.mark} className="flex min-h-11 items-center gap-3 border-t">
                      <ProviderMark provider={p} iconClassName="size-4" />
                      <span aria-hidden="true" className="mr-auto">
                        {p.name}
                      </span>
                      <HarnessStatus
                        mark={p.mark}
                        name={product.name}
                        status={install.access[p.mark]!}
                        signIn={() => state.signIn(product, p.mark)}
                        retry={() => state.start(product, [p.mark])}
                      />
                    </div>
                  ))}
              </div>
            </div>
            <p>
              {ready
                ? 'You are signed in. Reload this session and I can record the voiceover.'
                : 'Sign in for Codex when you are ready. I will write the script in the meantime.'}
            </p>
          </>
        )}
      </div>
      {step === 'proposal' ? (
        <RequestCardFrame
          label="Extension request"
          icon={<PluginIcon />}
          title={'Codex wants to add ' + product.name}
          onCancel={() => go('declined')}
        >
          <div className="flex flex-col gap-3 px-4 pt-2 text-row">
            <div className="flex items-center gap-3">
              <ResourceIcon item={product} />
              <span className="flex min-w-0 flex-col">
                <span>{product.description}</span>
                <Publisher product={product} />
              </span>
            </div>
            <HarnessPicker product={product} chosen={chosen} choose={pick} />
            <div className="flex flex-wrap items-center justify-between gap-2">
              <span>Use in</span>
              <ScopeChoice project={project} choose={setProject} />
            </div>
            <WrittenPlaces product={product} chosen={chosen} project={project} label="What will change" />
          </div>
          <div className="flex flex-wrap gap-2 px-4 pt-3 pb-4">
            <Button
              disabled={!chosen.length}
              onClick={() => {
                state.add(product, chosen, project, { agent: 'Codex', session })
                go('added')
              }}
            >
              Add
            </Button>
            <Button variant="outline" onClick={() => go('declined')}>
              Not now
            </Button>
          </div>
        </RequestCardFrame>
      ) : step === 'change' && change ? (
        <RequestCardFrame
          label="Extension request"
          icon={<PluginIcon />}
          title={'Codex wants to change ' + product.name}
          onCancel={() => go('declined')}
        >
          <div className="flex items-center gap-3 px-4 pt-2 text-row">
            <ResourceIcon item={product} />
            <p>{effect}</p>
          </div>
          <div className="flex flex-wrap gap-2 px-4 pt-3 pb-4">
            <Button
              onClick={() => {
                if (change.kind === 'retry') state.start(product, failed)
                else
                  state.edit(product.id, (current) => ({
                    ...current,
                    exceptions: { ...current.exceptions, 'ledger-api': [] }
                  }))
                go('changed')
              }}
            >
              Apply change
            </Button>
            <Button variant="outline" onClick={() => go('declined')}>
              Not now
            </Button>
          </div>
        </RequestCardFrame>
      ) : (
        <CardComposer
          draft={draft}
          onDraftChange={type}
          turn="idle"
          sendMode="send"
          onSend={() => {
            if (step !== 'draft') return
            ask(draft)
            type('')
            go(change ? 'change' : 'proposal')
          }}
          onStop={() => {}}
          skills={[]}
          onRemoveSkill={() => {}}
          model={<FixedModelPicker />}
          workMode={<RuntimeModePicker modes={runtimeModes} modeId={mode} onModeChange={setMode} iconOnly />}
        />
      )}
    </div>
  )
}
