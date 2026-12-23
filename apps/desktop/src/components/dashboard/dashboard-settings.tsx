import { ChoiceRow, SettingsGroup, SettingsNote, SettingsRow } from '@/components/settings/settings-rows'
import { Switch } from '@/components/ui/switch'
import { ToggleGroup, ToggleGroupItem } from '@/components/ui/toggle-group'
import { dashboardLayouts, type DashboardLayout } from '@/lib/dashboard-layout'
import { DashboardModelPicker } from './dashboard-model-picker'
import { layoutOptions, type DashboardActions, type DashboardView } from './dashboard-view'

function LayoutPreview({ layout }: { layout: DashboardLayout }) {
  return (
    <span
      aria-hidden="true"
      className="grid h-12 w-20 max-w-full grid-cols-6 grid-rows-4 gap-0.5 rounded-md bg-inset p-1 *:rounded-xs"
    >
      {layout === 'overview' ? (
        <>
          <span className="col-span-2 bg-current/25" />
          <span className="col-span-2 bg-current/25" />
          <span className="col-span-2 bg-current/25" />
          <span className="col-span-6 bg-current/60" />
          <span className="col-span-3 row-span-2 bg-current/25" />
          <span className="col-span-3 row-span-2 bg-current/25" />
        </>
      ) : layout === 'priorities' ? (
        <>
          <span className="col-span-4 bg-current/60" />
          <span className="col-span-2 row-span-2 bg-current/25" />
          <span className="col-span-4 row-span-2 bg-current/25" />
          <span className="col-span-2 row-span-2 bg-current/25" />
          <span className="col-span-4 bg-current/25" />
        </>
      ) : (
        <>
          <span className="col-span-3 row-span-4 bg-current/25" />
          <span className="col-span-3 row-span-3 bg-current/25" />
          <span className="col-span-3 bg-current/60" />
        </>
      )}
    </span>
  )
}

export function DashboardSettings({
  view,
  actions,
  minutes,
  onChange,
  error
}: {
  view: Pick<DashboardView, 'layout' | 'selectedProject' | 'focusProject' | 'catalogs' | 'model' | 'effort' | 'busy'>
  actions: Pick<DashboardActions, 'setFocus' | 'update' | 'setEffort'> & { setLayout(layout: DashboardLayout): void }
  minutes: number
  onChange: (value: number) => void
  error?: string
}) {
  return (
    <>
      <SettingsGroup title="Layout">
        <div className="px-4 pt-3">
          <ToggleGroup
            type="single"
            aria-label="Dashboard layout"
            className="grid w-full grid-cols-3"
            value={view.layout}
            onValueChange={(next) => {
              const layout = dashboardLayouts.find((id) => id === next)
              if (layout) actions.setLayout(layout)
            }}
          >
            {dashboardLayouts.map((layout) => (
              <ToggleGroupItem
                key={layout}
                value={layout}
                className="h-full flex-col gap-2 px-1 py-3 text-center whitespace-normal"
              >
                <LayoutPreview layout={layout} />
                {layoutOptions[layout].label}
              </ToggleGroupItem>
            ))}
          </ToggleGroup>
          <p className="mt-2 text-xs text-muted-foreground" aria-live="polite">
            {layoutOptions[view.layout].help}
          </p>
        </div>
        <SettingsRow
          label="Focus mode"
          description="Show one full recap above chat. Turn off Focus to return to your layout."
        >
          <Switch
            aria-label="Focus mode"
            checked={view.focusProject !== undefined}
            onCheckedChange={(on) => actions.setFocus(on ? (view.selectedProject ?? '') : undefined)}
          />
        </SettingsRow>
      </SettingsGroup>
      <SettingsGroup title="Recaps and chat">
        <SettingsRow
          label="Dashboard model"
          description="Used for recaps, chat and drafts. Changing the model clears saved recaps."
        >
          <DashboardModelPicker view={view} actions={actions} inSettings />
        </SettingsRow>
        <ChoiceRow
          label="Automatic recap"
          description="When Dashboard is visible, send changed project summaries and notes to your model at this interval. Uses your plan."
          options={{
            '0': 'Off',
            '5': '5 minutes',
            '10': '10 minutes',
            '20': '20 minutes',
            '30': '30 minutes',
            '60': '1 hour',
            '180': '3 hours',
            '300': '5 hours',
            '1440': 'Daily'
          }}
          value={String(minutes)}
          onChange={(v) => onChange(Number(v))}
        />
        {minutes > 0 && !view.model && (
          <SettingsNote>Automatic recap is paused until a Dashboard model is available and selected.</SettingsNote>
        )}
        {error && <SettingsNote>{error}</SettingsNote>}
      </SettingsGroup>
    </>
  )
}
