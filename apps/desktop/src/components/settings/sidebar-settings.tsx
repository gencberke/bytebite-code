import { ToggleGroup, ToggleGroupItem } from '@/components/ui/toggle-group'
import { sessionCardLayouts, type SessionCardLayout, type SessionCardPreferences } from '@/lib/session-card-layout'
import { shortcutLabel } from '@/lib/shortcuts'
import { ChoiceRow, SettingsGroup } from './settings-rows'
import { ExampleCard, finishedExample, SidebarExamples } from './sidebar-examples'

type SidebarSettingsValue = { view: 'projects' | 'activity'; cards: SessionCardPreferences }

const layoutLabels: Record<SessionCardLayout, string> = {
  reply: 'Latest reply',
  details: 'Details first',
  title: 'Title first',
  compact: 'Compact'
}

/** The list as the current choices draw it. */
function SidebarPreview({ view, cards }: SidebarSettingsValue) {
  return (
    <div
      role="img"
      aria-label="Preview of the sidebar"
      data-color-area="sidebar"
      className="sticky top-0 hidden w-70 shrink-0 flex-col overflow-hidden rounded-lg bg-sidebar px-2 py-3 text-sidebar-foreground select-none @3xl/settings:flex"
    >
      <div inert aria-hidden="true" className="contents">
        <SidebarExamples view={view} cards={cards} />
      </div>
    </div>
  )
}

/** Which list the sidebar opens with, and how Activity draws a Session. */
export function SidebarSettings({
  value,
  onChange
}: {
  value: SidebarSettingsValue
  onChange: (patch: Partial<SidebarSettingsValue>) => void
}) {
  const { cards } = value
  const change = (patch: Partial<SessionCardPreferences>) => onChange({ cards: { ...cards, ...patch } })
  return (
    <div className="flex items-start gap-6">
      <div className="flex min-w-0 flex-1 flex-col gap-6">
        <SettingsGroup title="List" showTitle={false}>
          <ChoiceRow
            label="View"
            description={`Switch with ${shortcutLabel('projects-view')} and ${shortcutLabel('activity-view')}.`}
            value={value.view}
            options={{ projects: 'Projects', activity: 'Activity' }}
            onChange={(view) => onChange({ view })}
          />
        </SettingsGroup>
        <SettingsGroup title="Session cards" description="How a session looks in Activity.">
          <ToggleGroup
            type="single"
            aria-label="Session cards"
            className="flex w-full flex-col items-stretch gap-1 bg-transparent px-2"
            value={cards.layout}
            onValueChange={(next) => {
              const layout = sessionCardLayouts.find((id) => id === next)
              if (layout) change({ layout })
            }}
          >
            {sessionCardLayouts.map((layout) => (
              <ToggleGroupItem
                key={layout}
                value={layout}
                aria-label={layoutLabels[layout]}
                className="h-auto flex-col items-stretch gap-1.5 p-2 text-left"
              >
                <span className="px-1">{layoutLabels[layout]}</span>
                <span
                  inert
                  aria-hidden="true"
                  data-color-area="sidebar"
                  className="block rounded-md bg-sidebar p-1 font-normal text-sidebar-foreground ring-1 ring-border ring-inset"
                >
                  <ExampleCard example={finishedExample} cards={{ ...cards, layout }} />
                </span>
              </ToggleGroupItem>
            ))}
          </ToggleGroup>
          <ChoiceRow
            label="Harness icon"
            description="Bottom right leaves more room for titles."
            value={cards.harness}
            options={{ start: 'Before the title', end: 'Bottom right' }}
            onChange={(harness) => change({ harness })}
          />
          <ChoiceRow
            label="Computer name"
            description="Shown once your sessions run on several computers."
            value={cards.computerNames}
            options={{ others: 'Other computers', every: 'Every session' }}
            onChange={(computerNames) => change({ computerNames })}
          />
        </SettingsGroup>
      </div>
      <SidebarPreview {...value} />
    </div>
  )
}
