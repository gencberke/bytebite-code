// DRAFT (GEN-414), not approved: a first sketch of choosing the picker's models in Settings → Providers.
// Nothing here is connected. The owner has not reviewed it. Delete once it is decided.
import { useState } from 'react'
import { SettingsPage } from '@/components/settings/settings-page'
import { SettingsGroup, SettingsNote } from '@/components/settings/settings-rows'
import { Button } from '@/components/ui/button'
import { Checkbox } from '@/components/ui/checkbox'
import { defineFixture } from '@/fixtures/define-fixture'
import { cn } from '@/lib/class-names'
import { longCatalog, type DraftProvider } from './model-picker-parts'

function ProviderModels({ entry }: { entry: DraftProvider }) {
  const [hidden, setHidden] = useState<string[]>(entry.id === 'opencode' ? ['kimi-k3', 'grok-code'] : ['haiku'])
  const count = entry.models.filter((model) => !hidden.includes(model.id)).length
  return (
    <SettingsGroup
      title={entry.provider.name}
      description={`${count} of ${entry.models.length} models in the picker`}
      action={
        hidden.length > 0 ? (
          <Button size="xs" variant="ghost" onClick={() => setHidden([])}>
            Show all
          </Button>
        ) : undefined
      }
    >
      <div className="px-2">
        {entry.models.map((model) => (
          <label key={model.id} className="menu-item">
            <Checkbox
              checked={!hidden.includes(model.id)}
              onCheckedChange={(checked) =>
                setHidden((current) =>
                  checked === true ? current.filter((id) => id !== model.id) : [...current, model.id]
                )
              }
            />
            <span className={cn('min-w-0 flex-1 truncate', hidden.includes(model.id) && 'text-muted-foreground')}>
              {model.label}
            </span>
            {model.id === 'sonnet' ? (
              <span className="text-xs text-muted-foreground">Default for ledger-api</span>
            ) : null}
          </label>
        ))}
      </div>
    </SettingsGroup>
  )
}
export const providerSettings = defineFixture({
  width: 1100,
  render: () => (
    <div className="h-200">
      <SettingsPage pageId="providers" onPageChange={() => undefined} onClose={() => undefined}>
        {[longCatalog[0]!, longCatalog[3]!].map((entry) => (
          <ProviderModels key={entry.id} entry={entry} />
        ))}
        <SettingsNote>
          Hidden models leave the picker only. Sessions, drafts and queued messages that use one keep working, and new
          models show on their own.
        </SettingsNote>
      </SettingsPage>
    </div>
  )
})
