import type { CustomScenesSource, CustomScenesState } from '../app-source/custom-scenes-source'
import type { CustomScenes } from '../generated/contracts'

/**
 * The user's scene files, read on demand. A file whose text has not changed stays the same object,
 * and a read that changes nothing is not published, so a scene on show keeps running.
 */
export class RealCustomScenes implements CustomScenesSource {
  private state: CustomScenesState = { folder: '', files: [] }
  private readonly listeners = new Set<() => void>()
  private readonly readFolder: () => Promise<CustomScenes>
  readonly openFolder: () => Promise<void>
  private latest = 0

  constructor(readFolder: () => Promise<CustomScenes>, openFolder: () => Promise<void>) {
    this.readFolder = readFolder
    this.openFolder = openFolder
  }

  read = () => this.state

  subscribe = (listener: () => void) => {
    this.listeners.add(listener)
    return () => this.listeners.delete(listener)
  }

  refresh = async () => {
    const attempt = ++this.latest
    let next: CustomScenesState
    try {
      const { folder, files } = await this.readFolder()
      const before = new Map(this.state.files.map((file) => [file.file, file]))
      next = {
        folder,
        files: files.map((file) => {
          const known = before.get(file.file)
          return known && known.text === file.text && known.error === file.error ? known : file
        })
      }
    } catch (error) {
      // The scenes read before stay usable.
      next = { ...this.state, error: typeof error === 'string' ? error : 'The scenes folder could not be read.' }
    }
    if (attempt !== this.latest) return
    const same =
      next.folder === this.state.folder &&
      next.error === this.state.error &&
      next.files.length === this.state.files.length &&
      next.files.every((file, i) => file === this.state.files[i])
    if (same) return
    this.state = next
    for (const listener of this.listeners) listener()
  }
}
