import { ChoiceRow } from './settings-rows'

export type FileLinkTarget = 'side-panel' | 'editor'
export type EditorSetting = 'system' | 'vscode' | 'cursor'

/** Where file links open and in which editor (GEN-250). */
export function FileLinkRows({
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
    <>
      <ChoiceRow
        label="Open file links in"
        value={openIn}
        options={{ 'side-panel': 'Side panel', editor: 'Preferred editor' }}
        onChange={onOpenIn}
      />
      <ChoiceRow
        label="Preferred editor"
        value={editor}
        placeholder="Choose editor"
        description={editor === null ? 'The saved editor is unrecognized. Choose an editor.' : undefined}
        options={{ system: 'Default app', vscode: 'VS Code', cursor: 'Cursor' }}
        onChange={onEditor}
      />
    </>
  )
}
