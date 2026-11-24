import { SettingsChoice, SettingsGroup, SettingsRow } from './settings-rows'

export type FileLinkTarget = 'side-panel' | 'editor'
export type EditorSetting = 'system' | 'vscode' | 'cursor'

const editorNames: Record<EditorSetting, string> = { system: 'Default app', vscode: 'VS Code', cursor: 'Cursor' }

/**
 * Pending design (GEN-250, D-62): the Editor group with where a file link in a conversation
 * opens. By default it opens in the side panel's Files tab at its line, with one action to
 * open the editor; the setting restores opening the editor directly. The editor itself stays
 * its own choice, since the Files tab's "Open in" uses it either way. It would replace the
 * Editor group of `ApplicationSettings`, whose one row is today named "Open file links in".
 */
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
      <SettingsRow
        label="Open file links in"
        description="A file and line in a conversation opens in the Files tab of the side panel, or in your editor."
      >
        <SettingsChoice
          label="Open file links in"
          value={openIn}
          choices={[
            { value: 'side-panel', label: 'Side panel' },
            { value: 'editor', label: editor ? editorNames[editor] : 'Editor' }
          ]}
          onValueChange={onOpenIn}
        />
      </SettingsRow>
      <SettingsRow
        label="Editor"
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
