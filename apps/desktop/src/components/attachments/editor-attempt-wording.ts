// How the editor notice names the editor it asked and the file target it opened.

export function editorName(editor: string | undefined) {
  return editor === 'vscode' ? 'VS Code' : editor === 'cursor' ? 'Cursor' : editor === 'system' ? 'System editor' : undefined
}

/** `path`, then `:line` and `:column` when the target names them. */
export function editorTarget(path: string, line?: number, column?: number) {
  return `${path}${line === undefined ? '' : `:${line}`}${column === undefined ? '' : `:${column}`}`
}
