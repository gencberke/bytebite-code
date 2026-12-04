import { SettingsChoice, SettingsGroup, SettingsRow } from './settings-rows'

export type FileLinkTarget = 'side-panel' | 'editor'
export type EditorSetting = 'system' | 'vscode' | 'cursor'

const editorNames: Record<EditorSetting, string> = { system: 'Default app', vscode: 'VS Code', cursor: 'Cursor' }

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
  onOpenIn?: (value: FileLinkTarget) => void
  onEditor: (value: EditorSetting) => void
}) {
  return (
    <SettingsGroup title="Editor">
      <SettingsRow
        label="Open file links in"
        description="A file and line in a conversation opens in the side panel, or in your editor."
      >
        <SettingsChoice
          label="Open file links in"
          value={openIn}
          choices={[
            { value: 'side-panel', label: 'Side panel' },
            { value: 'editor', label: editor ? editorNames[editor] : 'Editor' }
          ]}
          onValueChange={(value) => onOpenIn?.(value)}
        />
      </SettingsRow>
      <SettingsRow
        label="Preferred editor"
        description={
          editor === null
            ? 'The saved editor is unrecognized. Choose an editor.'
            : 'Used by Open in editor, and by file links when they open in the editor.'
        }
      >
        <SettingsChoice
          label="Editor"
          value={editor ?? undefined}
          choices={[
            { value: 'system', label: 'System' },
            { value: 'vscode', label: 'VS Code' },
            { value: 'cursor', label: 'Cursor' }
          ]}
          onValueChange={onEditor}
        />
      </SettingsRow>
    </SettingsGroup>
  )
}
