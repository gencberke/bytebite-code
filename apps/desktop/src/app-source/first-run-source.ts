/** The first run can end in Settings → Providers, where a signed-out account signs in (GEN-245). */
export type FirstRunEntry = 'provider-settings'

/**
 * Whether the first run (GEN-82) is finished. `undefined` until the settings store has been read;
 * the app opens only on a known answer, so an unreadable store never shows the first run again.
 */
export interface FirstRunSource {
  read(): boolean | undefined
  subscribe(listener: () => void): () => void
  /**
   * Records the first run as finished. The window leaves it once the save is accepted; a refused
   * or failed save resolves to its reason, so the first run can say so and try again (GEN-245).
   */
  complete(then?: FirstRunEntry): Promise<string | undefined>
  /** Where the app opens after the first run finished in this window, if it chose a page. */
  readEntry(): FirstRunEntry | undefined
}
