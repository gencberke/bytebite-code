import assert from 'node:assert/strict'
import test from 'node:test'
import { JSDOM } from 'jsdom'

// GEN-21: Enter on a focused option must choose that option, never submit an earlier choice.
// jsdom has no keyboard activation, so `press` adds the browser's default: a button whose
// key event was not cancelled is clicked (Enter on keydown, Space on keyup). Native WebKit
// behavior with physical keys is checked separately in the real app.
test('question card keys choose the focused option', async () => {
  const dom = new JSDOM('<!doctype html><html><body></body></html>', { url: 'http://localhost/' })
  const window = dom.window
  const globals = ['window', 'document', 'navigator', 'Node', 'Element', 'HTMLElement', 'HTMLInputElement']
  const previous = new Map<string, PropertyDescriptor | undefined>()
  const setGlobal = (name: string, value: unknown) => {
    previous.set(name, Object.getOwnPropertyDescriptor(globalThis, name))
    Object.defineProperty(globalThis, name, { configurable: true, writable: true, value })
  }
  for (const name of globals) setGlobal(name, window[name as keyof typeof window])
  setGlobal('HTMLButtonElement', window.HTMLButtonElement)
  setGlobal('IS_REACT_ACT_ENVIRONMENT', true)

  try {
    const React = await import('react')
    const { createRoot } = await import('react-dom/client')
    const { QuestionCard } = await import('../src/components/session-requests/question-card')
    const { colorQuestion } = await import('../src/components/session-requests/request-samples')

    const submitted: string[][] = []
    const container = document.createElement('div')
    document.body.append(container)
    const root = createRoot(container)

    const option = (label: string) => {
      const found = [...container.querySelectorAll<HTMLButtonElement>('[role="radio"]')].find((item) =>
        item.textContent?.includes(label)
      )
      assert.ok(found, `option ${label}`)
      return found
    }
    const press = async (target: HTMLButtonElement, key: 'Enter' | ' ') => {
      await React.act(async () => {
        target.focus()
        const init = { key, bubbles: true, cancelable: true }
        const down = target.dispatchEvent(new window.KeyboardEvent('keydown', init))
        const up = target.dispatchEvent(new window.KeyboardEvent('keyup', init))
        if (key === 'Enter' ? down : down && up) target.click()
      })
    }
    const checked = () =>
      [...container.querySelectorAll('[role="radio"][aria-checked="true"]')].map((item) => item.textContent)

    try {
      await React.act(async () =>
        root.render(
          <QuestionCard
            questions={[colorQuestion]}
            initialAnswers={[{ questionId: 'color', optionIds: ['blue'], text: '' }]}
            onSubmit={(answers) => submitted.push(answers[0]?.optionIds ?? [])}
          />
        )
      )

      // Blue was chosen earlier; focus moves to Red and Enter is pressed.
      await press(option('Red'), 'Enter')
      assert.deepEqual(submitted, [], 'Enter on an option does not submit')
      assert.deepEqual(checked(), [option('Red').textContent], 'Enter chooses the focused option')

      await press(option('Green'), ' ')
      assert.deepEqual(checked(), [option('Green').textContent], 'Space chooses the focused option')

      const send = [...container.querySelectorAll('button')].find((item) => item.textContent === 'Submit')
      assert.ok(send)
      await press(send, 'Enter')
      assert.deepEqual(submitted, [['green']], 'Submit sends the chosen option')

      const group = option('Red').closest('[role="radiogroup"]')
      assert.ok(group, 'options form a radio group')
      assert.equal(group.getAttribute('aria-label'), colorQuestion.prompt)
      assert.equal(group.querySelectorAll('[role="radio"]').length, colorQuestion.options.length)
    } finally {
      await React.act(async () => root.unmount())
      container.remove()
    }
  } finally {
    dom.window.close()
    for (const [name, descriptor] of previous) {
      if (descriptor) Object.defineProperty(globalThis, name, descriptor)
      else Reflect.deleteProperty(globalThis, name)
    }
  }
})
