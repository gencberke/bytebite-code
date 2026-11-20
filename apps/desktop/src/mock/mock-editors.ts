import { EditorAttempts } from '../app/editor-attempts.ts'
import type { EditorOpenResult, EditorPreference } from '../generated/contracts'
import type { MockClock } from './mock-clock'

export type EditorProfile = 'ready' | 'unavailable'

/** Simulate editor IO without opening files from the fixture or any other folder. */
export class MockEditors {
  private profile: EditorProfile = 'ready'
  private preference: EditorPreference = 'system'
  readonly attempts: EditorAttempts

  constructor(clock: MockClock, workspace: (sessionId: string) => string | undefined) {
    this.attempts = new EditorAttempts(
      (request) =>
        new Promise<EditorOpenResult>((resolve, reject) => {
          const profile = this.profile
          clock.schedule(500, () => {
            if (!request.path.trim()) reject(new Error('The file target is invalid.'))
            else if (profile === 'unavailable')
              reject(new Error('The selected editor is unavailable in the mock. Retry or choose another editor.'))
            else
              resolve({ positionForwarded: this.preference !== 'system' && request.line !== undefined, notice: null })
          })
        }),
      (request) => ({
        editor: this.preference,
        displayPath: request.path.startsWith('/')
          ? request.path
          : `${workspace(request.sessionId)?.replace(/\/$/, '') ?? ''}/${request.path}`
      })
    )
  }

  setPreference(preference: EditorPreference) {
    this.preference = preference
  }

  setProfile(profile: EditorProfile) {
    this.profile = profile
  }

  profileFor() {
    return this.profile
  }
}
