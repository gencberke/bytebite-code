/** Host operations have a simulated implementation in mock mode. */
export interface PlatformSource {
  chooseWorkspace(): Promise<string | null>
  quit(): Promise<void>
}
