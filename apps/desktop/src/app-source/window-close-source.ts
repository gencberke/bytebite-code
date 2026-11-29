/**
 * The host's question when closing the last window would shut down live work while the close
 * preference is off (window-close-and-quit spec). `read` says whether that question is open.
 */
export interface WindowCloseSource {
  read(): boolean
  subscribe(listener: () => void): () => void
  /** Close the window and quit, stopping the work. */
  confirm(): void
  /** Leave the window and the work as they were. */
  cancel(): void
}
