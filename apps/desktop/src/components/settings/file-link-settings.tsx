import { ChoiceRow, SettingsGroup } from './settings-rows'

export type FileLinkTarget = 'side-panel' | 'editor'
export type EditorSetting = 'system' | 'vscode' | 'cursor'

/** The General page's destination and external editor choices (GEN-250). */
export function FileLinkSettings({
  openIn,
  editor,
  onOpenIn,
  onEditor
}: {
  openIn: FileLinkTarget
  /** `null`: the saved editor is not one the app knows. */
  editor: EditorSetting | null
  onOpenIn: (value: FileLinkTarget) => void
  onEditor: (value: EditorSetting) => void
}) {
  return (
    <SettingsGroup title="Editor">
      <ChoiceRow
        label="Open file links in"
        description="Choose where file links in conversations open."
        value={openIn}
        options={{ 'side-panel': 'Side panel', editor: 'Preferred editor' }}
        onChange={onOpenIn}
      />
      <ChoiceRow
        label="Preferred editor"
        value={editor}
        description={editor === null ? 'The saved editor is unrecognized. Choose an editor.' : undefined}
        options={{ system: 'Default app', vscode: 'VS Code', cursor: 'Cursor' }}
        onChange={onEditor}
      />
    </SettingsGroup>
  )
}
