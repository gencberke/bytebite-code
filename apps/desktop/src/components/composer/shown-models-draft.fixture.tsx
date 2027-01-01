// DRAFT (GEN-414), not approved: choosing which of a provider's models the picker offers. The first
// drawing, a switch per model under each provider, did not read at forty models (owner, 2027-01-01).
import type { ReactNode } from 'react'
import { ProviderTile } from '@/components/settings/provider-parts'
import { SettingsPage } from '@/components/settings/settings-page'
import { SettingsGroup } from '@/components/settings/settings-rows'
import { IconButton } from '@/components/ui/icon-button'
import { CheckCircleIcon, ChevronRightMdIcon, DotsHorizontalIcon } from '@/components/ui/icons'
import { RowButton } from '@/components/ui/row-button'
import { defineFixture } from '@/fixtures/define-fixture'
import { ProviderModelsPage } from './shown-models-draft'
import { codex, handful, manySources, openCode, providerModels } from './shown-models-samples-draft'

const page = (children: ReactNode, width = 1100) =>
  defineFixture({
    width,
    render: () => (
      <div className="h-200">
        <SettingsPage pageId="providers" onPageChange={() => undefined} onClose={() => undefined}>
          {children}
        </SettingsPage>
      </div>
    )
  })

/** The Providers page stays short: each provider says how many models it shows and leads to them. */
export const providersPage = page(
  <SettingsGroup title="Providers" showTitle={false}>
    {providerModels.map(({ id, provider, version, sources }) => {
      const total = sources.reduce((sum, { names }) => sum + names.length, 0)
      const shown = id === 'opencode' || id === 'codex' ? handful[id].length : total
      return (
        <div key={id} className="flex flex-col px-4 py-2">
          <div className="flex items-center gap-3">
            <ProviderTile mark={provider} />
            <span className="min-w-0 flex-1 truncate text-row">{provider.name}</span>
            <span className="flex items-center gap-1.5 text-xs text-muted-foreground tabular-nums">
              <CheckCircleIcon className="size-3.5 text-status-success" />
              <span className="text-foreground">Ready</span>
              {version}
            </span>
            <IconButton size="xs" label={`${provider.name} actions`} className="text-muted-foreground">
              <DotsHorizontalIcon />
            </IconButton>
          </div>
          <div className="pl-8">
            <RowButton className="h-control-xs w-auto gap-1 rounded-md px-2 text-xs text-muted-foreground tabular-nums">
              {shown === total ? `All ${total} models` : `${shown} of ${total} models`}
              <ChevronRightMdIcon className="size-3.5" />
            </RowButton>
          </div>
        </div>
      )
    })}
  </SettingsGroup>
)
export const openCodeModels = page(<ProviderModelsPage view={openCode} keep={handful.opencode} />)
export const everythingShown = page(<ProviderModelsPage view={openCode} />)
export const onlyShown = page(<ProviderModelsPage view={openCode} keep={handful.opencode} initialListed="shown" />)
export const search = page(<ProviderModelsPage view={openCode} keep={handful.opencode} initialQuery="flash" />)
export const codexModels = page(<ProviderModelsPage view={codex} keep={handful.codex} />)
export const hundredsOfModels = page(<ProviderModelsPage view={manySources} keep={handful.opencode} />)
export const narrow = page(<ProviderModelsPage view={openCode} keep={handful.opencode} />, 520)
/** The plain alternative: every full name, in columns. */
export const plainNames = page(<ProviderModelsPage view={openCode} keep={handful.opencode} layout="names" />)
