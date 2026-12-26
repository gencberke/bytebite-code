/** Host operations the controller asks the platform for. */
export interface PlatformSource {
  readonly remote?: import('./remote-source').RemoteDevices
  /** For desktops where the system does not handle the last tab's close shortcut. */
  requestWindowClose?(): Promise<void>
  chooseWorkspace(): Promise<string | null>
}
