import { useId } from 'react'
import { ChoiceRow, SettingsGroup, SettingsNote, SettingsRow } from '@/components/settings/settings-rows'
import { ToggleGroup, ToggleGroupItem } from '@/components/ui/toggle-group'
import { dashboardLayouts, type DashboardLayout } from '@/lib/dashboard-layout'
import { DashboardModelPicker } from './dashboard-model-picker'
import { layoutOptions, type DashboardActions, type DashboardView } from './dashboard-view'

function LayoutPreview({ layout }: { layout: DashboardLayout }) {
  return (
    <span
      aria-hidden="true"
      className="grid h-12 w-20 max-w-full grid-flow-dense grid-cols-6 grid-rows-4 gap-0.5 rounded-md bg-inset p-1 *:rounded-xs"
    >
      {layout === 'overview' ? (
        <>
          <span className="col-span-4 row-span-3 bg-current/25" />
          <span className="col-span-2 row-span-2 bg-current/25" />
          <span className="col-span-2 bg-current/25" />
          <span className="col-span-4 bg-current/60" />
          <span className="col-span-2 bg-current/25" />
        </>
      ) : (
        <>
          <span className="col-span-3 row-span-2 bg-current/25" />
          <span className="col-span-3 row-span-3 bg-current/25" />
          <span className="col-span-3 bg-current/25" />
          <span className="col-span-3 bg-current/25" />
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
  view: Pick<DashboardView, 'layout' | 'catalogs' | 'model' | 'effort' | 'busy'>
  actions: Pick<DashboardActions, 'update' | 'setEffort'> & { setLayout(layout: DashboardLayout): void }
  minutes: number
  onChange: (value: number) => void
  error?: string
}) {
  const modelDescription = useId()
  return (
    <>
      <SettingsGroup title="Layout">
        <div className="px-4 py-3">
          <ToggleGroup
            type="single"
            aria-label="Dashboard layout"
            className="grid w-full grid-cols-2"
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
      </SettingsGroup>
      <SettingsGroup title="Recaps and chat">
        <SettingsRow
          label="Dashboard model"
          description="Used for recaps, chat and drafts. Changing the model clears saved recaps."
          descriptionId={modelDescription}
        >
          <DashboardModelPicker view={view} actions={actions} field={{ label: 'Dashboard model', descriptionId: modelDescription }} />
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
        {error && (
          <SettingsNote>
            <span role="alert">{error}</span>
          </SettingsNote>
        )}
      </SettingsGroup>
    </>
  )
}
