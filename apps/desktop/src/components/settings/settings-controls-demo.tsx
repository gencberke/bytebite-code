// GEN-299 proposal. Keep a single value in the row and reveal alternatives on demand.
import { Button } from '@/components/ui/button'
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuRadioGroup,
  DropdownMenuRadioItem,
  DropdownMenuTrigger
} from '@/components/ui/dropdown-menu'
import { ChevronDownMdIcon } from '@/components/ui/icons'
import { Switch } from '@/components/ui/switch'
import type { TimelineDetail } from '@/components/session-timeline/timeline-detail'
import { shortcutLabel } from '@/lib/shortcuts'
import type { ApplicationSettingsView } from './application-settings-view'
import { SettingsGroup, SettingsRow } from './settings-rows'
import type { AppearanceSettingsValue } from './settings-sections'

function ChoiceRow<T extends string>({
  label,
  description,
  options,
  value,
  onChange
}: {
  label: string
  description?: string
  options: Record<T, string>
  value: T
  onChange: (value: T) => void
}) {
  const keys = Object.keys(options) as T[]
  return (
    <SettingsRow label={label} description={description}>
      <DropdownMenu>
        <DropdownMenuTrigger asChild>
          <Button variant="ghost" size="sm" className="ml-auto font-normal" aria-label={`${label}, ${options[value]}`}>
            {options[value]}
            <ChevronDownMdIcon className="text-muted-foreground" />
          </Button>
        </DropdownMenuTrigger>
        <DropdownMenuContent align="end">
          <DropdownMenuRadioGroup
            value={value}
            onValueChange={(next) => {
              const key = keys.find((candidate) => candidate === next)
              if (key) onChange(key)
            }}
          >
            {keys.map((key) => (
              <DropdownMenuRadioItem key={key} value={key}>
                {options[key]}
              </DropdownMenuRadioItem>
            ))}
          </DropdownMenuRadioGroup>
        </DropdownMenuContent>
      </DropdownMenu>
    </SettingsRow>
  )
}

export function GeneralControlsDemo({
  value,
  onChange
}: {
  value: ApplicationSettingsView
  onChange: (value: ApplicationSettingsView) => void
}) {
  return (
    <>
      <SettingsGroup title="Sidebar">
        <ChoiceRow
          label="Sidebar view"
          description={`Switch views with ${shortcutLabel('projects-view')} and ${shortcutLabel('activity-view')}. Right-click the view switch to sort Activity.`}
          value={value.sidebar?.sidebarView ?? 'projects'}
          options={{ projects: 'Projects', activity: 'Activity' }}
          onChange={(sidebarView) => onChange({ ...value, sidebar: { sidebarView } })}
        />
      </SettingsGroup>
      <SettingsGroup title="Editor">
        <ChoiceRow
          label="Open file links in"
          description="Choose where file links in conversations open."
          value={value.fileLinkTarget ?? 'side-panel'}
          options={{ 'side-panel': 'Side panel', editor: 'Preferred editor' }}
          onChange={(fileLinkTarget) => onChange({ ...value, fileLinkTarget })}
        />
        <ChoiceRow
          label="Preferred editor"
          value={value.editor ?? 'system'}
          options={{ system: 'Default app', vscode: 'VS Code', cursor: 'Cursor' }}
          onChange={(editor) => onChange({ ...value, editor })}
        />
      </SettingsGroup>
    </>
  )
}

export function AppearanceControlsDemo({
  value,
  onChange
}: {
  value: AppearanceSettingsValue
  onChange: (value: AppearanceSettingsValue) => void
}) {
  return (
    <>
      <SettingsGroup title="Theme" showTitle={false}>
        <ChoiceRow
          label="Theme"
          value={value.theme}
          options={{ system: 'System', light: 'Light', dark: 'Dark' }}
          onChange={(theme) => onChange({ ...value, theme })}
        />
        <ChoiceRow
          label="Color theme"
          value={value.palette}
          options={{
            neutral: 'Neutral',
            warm: 'Warm',
            cool: 'Cool',
            midnight: 'Midnight',
            forest: 'Forest',
            graphite: 'Graphite'
          }}
          onChange={(palette) => onChange({ ...value, palette })}
        />
        <SettingsRow label="High contrast" description="Make text and dividers stand out.">
          <Switch
            aria-label="High contrast"
            checked={value.contrast === 'high'}
            onCheckedChange={(high) => onChange({ ...value, contrast: high ? 'high' : 'standard' })}
          />
        </SettingsRow>
        <ChoiceRow
          label="Motion"
          description="Reduced turns off animations and shows replies as they arrive."
          value={value.motion}
          options={{ system: 'System', full: 'Full', reduced: 'Reduced' }}
          onChange={(motion) => onChange({ ...value, motion })}
        />
      </SettingsGroup>
      <SettingsGroup title="Text">
        <ChoiceRow
          label="Font"
          value={value.font}
          options={{ system: 'System', geist: 'Geist' }}
          onChange={(font) => onChange({ ...value, font })}
        />
        <ChoiceRow
          label="Interface size"
          value={String(value.uiFontSize)}
          options={{ 13: '13 px', 14: '14 px', 15: '15 px', 16: '16 px' }}
          onChange={(size) => onChange({ ...value, uiFontSize: Number(size) })}
        />
        <ChoiceRow
          label="Code size"
          description="Applies to code blocks, diffs and command output."
          value={String(value.codeFontSize)}
          options={{ 12: '12 px', 13: '13 px', 14: '14 px' }}
          onChange={(size) => onChange({ ...value, codeFontSize: Number(size) })}
        />
      </SettingsGroup>
      <SettingsGroup title="Transparency" showTitle={false}>
        <ChoiceRow
          label="Transparency"
          description="Show the desktop through the window. Conversations stay more opaque for readability."
          value={value.translucency}
          options={{ off: 'Off', medium: '40%', high: '60%', max: '80%' }}
          onChange={(translucency) => onChange({ ...value, translucency })}
        />
      </SettingsGroup>
    </>
  )
}

export function TranscriptControlsDemo({
  value,
  onChange
}: {
  value: TimelineDetail
  onChange: (value: TimelineDetail) => void
}) {
  return (
    <SettingsGroup title="Detail level" description="Choose how much of the agent’s work opens by default.">
      <ChoiceRow
        label="Thinking"
        description="Shown when the provider shares it."
        value={value.reasoning}
        options={{ hidden: 'Hidden', folded: 'Folded', open: 'Open' }}
        onChange={(reasoning) => onChange({ ...value, reasoning })}
      />
      <SettingsRow label="Expand tool calls" description="When off, reads, edits and searches start folded.">
        <Switch
          aria-label="Expand tool calls"
          checked={value.toolCalls === 'open'}
          onCheckedChange={(open) => onChange({ ...value, toolCalls: open ? 'open' : 'folded' })}
        />
      </SettingsRow>
      <SettingsRow label="Expand command output" description="When off, output starts folded below each command.">
        <Switch
          aria-label="Expand command output"
          checked={value.commandOutput === 'open'}
          onCheckedChange={(open) => onChange({ ...value, commandOutput: open ? 'open' : 'folded' })}
        />
      </SettingsRow>
    </SettingsGroup>
  )
}
