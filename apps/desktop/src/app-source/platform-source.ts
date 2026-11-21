/** Host operations the controller asks the platform for. */
export interface PlatformSource {
  chooseWorkspace(): Promise<string | null>
}
