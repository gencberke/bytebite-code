import {
  ChoiceRow,
  SettingsChoice,
  SettingsGroup,
  SettingsNote,
  SettingsRow
} from '@/components/settings/settings-rows'
import { DashboardModelPicker } from './dashboard-model-picker'
import type { DashboardActions, DashboardView } from './dashboard-view'

export function DashboardSettings({
  view,
  actions,
  minutes,
  onChange,
  error
}: {
  view: Pick<DashboardView, 'focusProject' | 'catalogs' | 'model' | 'effort' | 'busy'>
  actions: Pick<DashboardActions, 'setFocus' | 'update' | 'setEffort'>
  minutes: number
  onChange: (value: number) => void
  error?: string
}) {
  return (
    <SettingsGroup title="Dashboard" showTitle={false}>
      <SettingsRow
        label="Layout"
        description="Overview includes sessions and usage. Focus keeps one full recap above the chat."
      >
        <SettingsChoice
          label="Dashboard layout"
          value={view.focusProject === undefined ? 'overview' : 'focus'}
          choices={[
            { value: 'overview', label: 'Overview' },
            { value: 'focus', label: 'Focus' }
          ]}
          onValueChange={(layout) => actions.setFocus(layout === 'focus' ? (view.focusProject ?? '') : undefined)}
        />
      </SettingsRow>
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
  )
}
