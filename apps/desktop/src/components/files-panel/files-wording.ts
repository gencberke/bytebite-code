export const filesTitle = 'Files'
export const unavailableWorkspace = 'The session workspace is unavailable.'
export const fileTabLimitNotice = 'Close a file tab before opening another.'
export const unnamedWorkspace = 'Workspace unavailable'
export const pageReadFailed = 'Could not load more files.'
export const folderReadFailed = 'Could not read this folder.'
export const folderLimit = 'This folder has too many entries to list.'
export const staleFolder = 'Could not refresh this folder. Showing its previous contents.'
export const loadMore = 'Load more'
export const retry = 'Retry'
export const loadingFiles = 'Loading files…'
export const unavailable = 'Unavailable'
export const unavailableSymlink = 'Unavailable symlink'
export const unavailableEntry = 'Unavailable entry'

export const fileMessages = {
  missing: 'This file could not be found.',
  absent: 'This file is no longer in the workspace.',
  unsupportedEncoding: 'This file is not supported UTF-8 text.',
  symlink: 'Symbolic links are unavailable for preview.',
  isDirectory: 'This path is a folder.',
  restrictedPath: 'This path is restricted.',
  invalidPosition: 'This file position is invalid.',
  workspaceUnavailable: unavailableWorkspace,
  timedOut: 'The file read timed out.',
  ioError: 'Could not read this file.',
  staleCursor: 'The file changed while it was being read.'
}

export const imageFailures = {
  svg: 'This SVG uses unsupported features or has no visible content.',
  encodedLimit: 'This image is too large to preview.',
  pixelLimit: 'This image has too many pixels to preview.',
  decodeFailed: 'This image is corrupt or uses an unsupported format.'
}

export const partialLineNotice = 'Only part of a long line is shown.'
export const scanLimitNotice = 'The requested line is beyond the preview scan limit. Open the file in your editor.'
export const shrankNotice = 'The file is shorter now. Moved to the last available line.'
export const endOfFileNotice = (line: number) => `The requested line is past the end of the file. Showing line ${line}.`
export const imageDetail = (format: string, width: number, height: number, size: string, animated: boolean) =>
  `${format} · ${width} × ${height} · ${size}${animated ? ' · Still frame' : ''}`
export const fileSize = (bytes: number) =>
  bytes < 1024 ? `${bytes} B` : `${Math.round(bytes / 1024).toLocaleString('en-US')} KB`
