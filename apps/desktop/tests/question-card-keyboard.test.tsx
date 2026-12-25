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

      const card = container.querySelector('section')!
      const input = container.querySelector('input')!
      assert.equal(document.getElementById(card.getAttribute('aria-describedby')!)?.textContent, colorQuestion.prompt)
      const keyDown = (target: HTMLElement, key: string, options: KeyboardEventInit) =>
        React.act(async () => {
          target.focus()
          target.dispatchEvent(
            new window.KeyboardEvent('keydown', { key, bubbles: true, cancelable: true, ...options })
          )
        })
      await keyDown(card, '1', { metaKey: true })
      await keyDown(card, '1', { ctrlKey: true })
      assert.deepEqual(checked(), [option('Blue').textContent], 'switching sidebar views leaves the answer alone')
      await keyDown(input, 'Enter', { isComposing: true })
      assert.deepEqual(submitted, [], 'accepting an input candidate does not send an answer')
      await keyDown(card, '3', {})
      assert.deepEqual(checked(), [option('Green').textContent], 'an unmodified digit still chooses an option')

      // A choice was made earlier; focus moves to Red and Enter is pressed.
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

// GEN-285: stepping past a required question by its chip must not let Submit send it unanswered.
test('Submit on the last question first goes to a required question still unanswered', async () => {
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
    const { colorQuestion, scopeQuestion } = await import('../src/components/session-requests/request-samples')

    const submitted: string[][][] = []
    const container = document.createElement('div')
    document.body.append(container)
    const root = createRoot(container)
    const button = (label: string) => {
      const found = [...container.querySelectorAll<HTMLButtonElement>('button')].find((item) =>
        item.textContent?.includes(label)
      )
      assert.ok(found, `button ${label}`)
      return found
    }
    const click = (target: HTMLButtonElement) => React.act(async () => target.click())
    const current = () => container.querySelector('[aria-current="step"]')?.textContent
    const required = { ...scopeQuestion, id: 'area', header: 'Area', optional: false }

    try {
      await React.act(async () =>
        root.render(
          <QuestionCard
            questions={[colorQuestion, required]}
            onSubmit={(answers) => submitted.push(answers.map((answer) => answer.optionIds))}
          />
        )
      )
      // The user skips the first question by its chip and answers the last one.
      await click(button('Area'))
      await click(button('Sidebar'))
      // Activating the focused Submit turns it into a disabled Next; the card keeps the keys.
      const submit = button('Submit')
      submit.focus()
      await click(submit)
      assert.deepEqual(submitted, [], 'nothing is sent with a required answer missing')
      assert.equal(current(), colorQuestion.header, 'Submit goes to the unanswered question')
      assert.ok(document.activeElement === container.querySelector('section'), 'focus returns to the card')

      await click(button('Red'))
      await React.act(async () => new Promise((resolve) => setTimeout(resolve, 250)))
      assert.equal(current(), 'Area')
      await click(button('Submit'))
      assert.deepEqual(submitted, [[['red'], ['sidebar']]], 'all required answers are sent once')

      // A card arriving in the other pane of a split leaves the user's place alone.
      const field = document.body.appendChild(document.createElement('textarea'))
      const arrive = (active: boolean) =>
        React.act(async () =>
          root.render(
            <div key={String(active)} data-pane-active={active}>
              <QuestionCard questions={[colorQuestion, required]} onSubmit={() => {}} />
            </div>
          )
        )
      field.focus()
      await arrive(false)
      assert.equal(document.activeElement, field)
      await arrive(true)
      assert.equal(document.activeElement, container.querySelector('section'))
      field.remove()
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
