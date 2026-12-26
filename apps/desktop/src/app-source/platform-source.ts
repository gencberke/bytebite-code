/** Host operations the controller asks the platform for. */
export interface PlatformSource {
  /** For desktops where the system does not handle the last tab's close shortcut. */
  requestWindowClose?(): Promise<void>
  chooseWorkspace(): Promise<string | null>
}
