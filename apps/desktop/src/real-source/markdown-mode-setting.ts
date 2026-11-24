import type { MarkdownMode } from '../app-source/workspace-files-source'
import type { Command, CommandReceipt } from '../generated/contracts'

export const markdownModeKey = 'workspaceFiles.markdownMode'

export class MarkdownModeSetting {
  private mode: MarkdownMode = 'source'
  private sequence = 0
  private pending = 0
  private queue = Promise.resolve()

  private readonly submit: (command: Command) => Promise<CommandReceipt>
  private readonly commandId: () => string

  constructor(submit: (command: Command) => Promise<CommandReceipt>, commandId: () => string) {
    this.submit = submit
    this.commandId = commandId
  }

  read = () => this.mode
  setting(sequence: number, value: unknown) {
    if (sequence < this.sequence) return
    this.sequence = sequence
    if (!this.pending) this.mode = value === 'preview' ? 'preview' : 'source'
  }

  save = (mode: MarkdownMode) => {
    this.mode = mode
    this.pending++
    const settled = () => {
      this.pending--
    }
    this.queue = this.queue
      .then(() =>
        this.submit({
          kind: 'saveSetting',
          commandId: this.commandId(),
          setting: { key: markdownModeKey, value: mode }
        })
      )
      .then(settled, settled)
  }
}
