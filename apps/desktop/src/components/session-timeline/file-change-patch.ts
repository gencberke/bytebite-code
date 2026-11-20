import { parsePatchFiles, type FileDiffMetadata } from '@pierre/diffs'

/** Parse the line-bearing sections of one file's patch for Pierre. */
export function parseFileChangePatch(patch: string): FileDiffMetadata[] {
  try {
    // Git leaves spaces unquoted. Pierre trims the header before parsing, so a
    // root filename made of spaces needs quotes in the display input.
    const displayPatch = patch.replace(/(^|\n)diff --git a\/( +) b\/\2(?=\n|$)/g, '$1diff --git "a/$2" "b/$2"')
    const patches = parsePatchFiles(displayPatch, { disableLineMatching: true, throwOnError: true })
    if (patches.length !== 1) return []
    const files = patches[0]?.files ?? []
    if (files.length > 1) {
      // Git repeats the header for a file type change. Compare it as written
      // because Pierre strips trailing spaces from unquoted paths.
      const headers = patch.split('\n').filter((line) => line.startsWith('diff --git '))
      if (headers.length !== files.length || headers.some((header) => header !== headers[0])) return []
    }
    return files
      .filter((file) => file.hunks.length > 0)
      .map((file) => {
        file.lang = 'text'
        // Partial patches omit context: render offsets count visible rows, not file coordinates.
        // This normalization follows T3 Code's compactPartialHunkOffsets; see third-party notices.
        if (file.isPartial) {
          let unified = 0
          let split = 0
          for (const hunk of file.hunks) {
            hunk.unifiedLineStart = unified
            hunk.splitLineStart = split
            unified += hunk.unifiedLineCount
            split += hunk.splitLineCount
          }
          file.unifiedLineCount = unified
          file.splitLineCount = split
        }
        return file
      })
  } catch {
    return []
  }
}
