// How provider cards word an instance's capabilities, and the reasons a save or removal failed
// when the engine gave none.

export function providerCapabilitiesLabel(capabilities: { questions: boolean; plan: boolean; steer: boolean }) {
  return [
    capabilities.questions ? 'Questions' : 'Questions unavailable',
    capabilities.plan ? 'Plan' : 'Plan unavailable',
    capabilities.steer ? 'Steering' : 'Steering unavailable'
  ].join(' · ')
}

export const providerSaveFailed = 'Provider settings could not be saved.'
export const providerRemoveFailed = 'Provider instance could not be removed.'
export const providerSignInFailed = 'The sign-in could not start.'
