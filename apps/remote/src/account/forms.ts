import { useRef, useState } from 'react'

function inputField(form: HTMLFormElement, name: string) {
  const input = form.elements.namedItem(name)
  if (!(input instanceof HTMLInputElement)) throw new Error('Reopen the form and try again.')
  return input
}

export function field(form: HTMLFormElement, name: string) {
  return inputField(form, name).value
}

// Keep passwords and one-time codes out of React state and clear the DOM on submit.
export function takeSecret(form: HTMLFormElement, name: string) {
  const input = inputField(form, name)
  const secret = input.value
  input.value = ''
  return secret
}

export function takePassword(form: HTMLFormElement, name = 'password') {
  const password = field(form, name)
  const bytes = new TextEncoder().encode(password).length
  if (bytes < 12 || bytes > 256) throw new Error('Use a password between 12 and 256 bytes.')
  return takeSecret(form, name)
}

export function useSubmission() {
  const locked = useRef(false)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')
  async function run(action: () => Promise<void>) {
    if (locked.current) return
    locked.current = true
    setBusy(true)
    setError('')
    try {
      await action()
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : 'Could not complete the request. Try again.')
    } finally {
      locked.current = false
      setBusy(false)
    }
  }
  return { run, busy, error, clear: () => setError('') }
}
