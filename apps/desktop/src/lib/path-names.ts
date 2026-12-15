// The parts of a path the app shows a file by (platform seam 10, "Path spelling and display").
// The engine sends a path inside the workspace relative and joined with `/` on every platform. A
// path outside it, as a provider reported it or as the operating system gave it, keeps its whole
// spelling: on Windows a drive (`C:\…`, `C:/…`) or share (`\\server\share\…`) path with `\`, `/`
// or both. Only that shape makes a path a Windows path, so in a POSIX path or a relative one a
// `\` stays part of a name, as macOS reads it.

/** The drive (`C:\`) or share (`\\server\share`) a Windows path starts with. */
const windowsRoot = /^(?:[A-Za-z]:[\\/]|\\\\[^\\/]*(?:[\\/][^\\/]*)?)/

/**
 * The name of the file or folder `path` points to: its last name, after any trailing separator.
 * Empty when the path has none, being empty or only a root such as `/`, `C:\` or `\\server\share`.
 */
export function fileNameOf(path: string): string {
  const root = windowsRoot.exec(path)?.[0]
  const names = root === undefined ? path.split('/') : path.slice(root.length).split(/[\\/]/)
  return names.filter(Boolean).at(-1) ?? ''
}

/**
 * `path` split at its last separator into its folder part and the name after it, so that
 * `folder + separator + name` is the path. A path without a separator is all name.
 */
export function pathParts(path: string): { folder: string; separator: string; name: string } {
  const at = windowsRoot.test(path) ? Math.max(path.lastIndexOf('/'), path.lastIndexOf('\\')) : path.lastIndexOf('/')
  if (at < 0) return { folder: '', separator: '', name: path }
  return { folder: path.slice(0, at), separator: path.charAt(at), name: path.slice(at + 1) }
}
