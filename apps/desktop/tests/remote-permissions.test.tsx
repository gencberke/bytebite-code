import assert from 'node:assert/strict'
import test from 'node:test'
import { JSDOM } from 'jsdom'
import type { RemotePeer } from '../src/remote-source/peer'

function connection(scopes: RemotePeer['scopes'], online = true) {
  const unsupported = async () => assert.fail('Rendering must not contact the host')
  const peer: RemotePeer = {
    accountId: 'account',
    hostId: 'host',
    deviceId: 'device',
    grantId: 'grant',
    label: 'Host',
    cursor: 'cursor',
    online,
    scopes,
    agent: unsupported,
    io: unsupported
  }
  return { peer }
}

test('pending requests remain readable and follow changes to respond permission and connectivity', async () => {
  const { window } = new JSDOM('<div id="app"></div>', { url: 'http://localhost/' })
  const previous = new Map<string, PropertyDescriptor | undefined>()
  for (const key of [
    'window',
    'document',
    'HTMLInputElement',
    'HTMLButtonElement',
    'HTMLElement',
    'Node',
    'Element',
    'IS_REACT_ACT_ENVIRONMENT'
  ]) {
    previous.set(key, Object.getOwnPropertyDescriptor(globalThis, key))
    const value = key === 'IS_REACT_ACT_ENVIRONMENT' ? true : window[key as keyof typeof window]
    Object.defineProperty(globalThis, key, { value, configurable: true, writable: true })
  }
  try {
    const React = await import('react')
    const { createRoot } = await import('react-dom/client')
    const { RemoteSessionContext } = await import('../src/components/remote/session-context')
    const { ApprovalCard } = await import('../src/components/session-requests/approval-card')
    const { QuestionCard } = await import('../src/components/session-requests/question-card')
    const { editApproval, colorQuestion } = await import('../src/components/session-requests/request-samples')
    const container = document.getElementById('app')!
    const root = createRoot(container)
    const calls: string[] = []
    const render = (value?: ReturnType<typeof connection>) =>
      React.act(async () => {
        root.render(
          <RemoteSessionContext.Provider value={value}>
            <ApprovalCard request={editApproval} onChoose={(id) => calls.push(id)} />
            <QuestionCard
              questions={[colorQuestion]}
              initialAnswers={[{ questionId: 'color', optionIds: ['blue'], text: '' }]}
              onSubmit={(answers) => calls.push(answers[0]!.optionIds[0]!)}
            />
          </RemoteSessionContext.Provider>
        )
      })
    const button = (label: string) => {
      const target = [...container.querySelectorAll('button')].find((item) => item.textContent === label)
      assert.ok(target, label)
      return target
    }
    const press = (key: string) =>
      container
        .querySelector('[aria-label="Question from the agent"]')!
        .dispatchEvent(new window.KeyboardEvent('keydown', { key, bubbles: true, cancelable: true }))
    try {
      for (const denied of [connection(['read', 'operate']), connection(['read', 'respond'], false)]) {
        await render(denied)
        assert.ok(container.textContent?.includes(colorQuestion.prompt))
        assert.ok(container.textContent?.includes(editApproval.subject!))
        assert.equal(container.querySelector('[aria-busy="true"]'), null)
        assert.equal(button('Details').disabled, false)
        assert.equal(button('Allow').disabled, true)
        assert.equal(button('Submit').disabled, true)
        assert.equal(container.querySelector('input')?.disabled, true)
        await React.act(async () => {
          button('Allow').click()
          press('1')
          press('Enter')
        })
        assert.deepEqual(calls, [])
      }
      await render(connection(['read', 'respond']))
      await React.act(async () => {
        button('Allow').click()
        press('Enter')
      })
      assert.deepEqual(calls, ['allow', 'blue'])
      await render(connection(['read']))
      assert.equal(button('Allow').disabled, true)
      assert.equal(button('Submit').disabled, true)
      await render()
      assert.equal(button('Allow').disabled, false)
      assert.equal(button('Submit').disabled, false)
    } finally {
      await React.act(async () => root.unmount())
    }
  } finally {
    window.close()
    for (const [key, descriptor] of previous) {
      if (descriptor) Object.defineProperty(globalThis, key, descriptor)
      else Reflect.deleteProperty(globalThis, key)
    }
  }
})

test('remote queues display the paused message while queue management remains on the host', async () => {
  const React = await import('react')
  const { renderToStaticMarkup } = await import('react-dom/server')
  const { RemoteSessionContext } = await import('../src/components/remote/session-context')
  const { QueuedMessages } = await import('../src/components/composer/queued-messages')
  const { TooltipProvider } = await import('../src/components/ui/tooltip')
  const ignore = () => {}
  const render = (value?: ReturnType<typeof connection>) =>
    renderToStaticMarkup(
      <RemoteSessionContext.Provider value={value}>
        <TooltipProvider>
          <QueuedMessages
            messages={[{ id: 'queued', text: 'Inspect the saved file' }]}
            paused={{ reason: 'Waiting for review', onResume: ignore }}
            canSteer
            onEdit={ignore}
            onSteer={ignore}
            onDelete={ignore}
          />
        </TooltipProvider>
      </RemoteSessionContext.Provider>
    )
  for (const remote of [connection(['read']), connection(['read', 'operate', 'respond'])]) {
    const markup = render(remote)
    assert.match(markup, /Inspect the saved file/)
    assert.match(markup, /Waiting for review/)
    assert.match(markup, /Hide queued messages/)
    assert.doesNotMatch(markup, /Edit in the composer|Delete queued message|>Steer|>Resume/)
  }
  const local = render()
  assert.match(local, /Edit in the composer/)
  assert.match(local, /Delete queued message/)
  assert.match(local, />Resume/)
})
