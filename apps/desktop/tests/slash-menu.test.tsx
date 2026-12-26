import assert from 'node:assert/strict'
import test from 'node:test'
import { JSDOM } from 'jsdom'
import type { SlashItemView, SlashMenuView } from '../src/components/composer/composer-view'

// A jsdom page installed as the global DOM; `restore` puts the old globals back.
function installDom() {
  const dom = new JSDOM('<!doctype html><div id="root"></div>', { url: 'http://localhost/' })
  const window = dom.window
  const globals = new Map<string, unknown>([
    ['window', window],
    ['document', window.document],
    ['navigator', window.navigator],
    ['HTMLElement', window.HTMLElement],
    ['CustomEvent', window.CustomEvent],
    ['getComputedStyle', window.getComputedStyle.bind(window)],
    ['MutationObserver', window.MutationObserver],
    ['Element', window.Element],
    ['Node', window.Node],
    ['DOMRect', window.DOMRect],
    ['CSS', { escape: (value: string) => value.replace(/[^\w-]/g, (char) => `\\${char}`) }],
    ['requestAnimationFrame', () => 0],
    ['cancelAnimationFrame', () => {}],
    [
      'ResizeObserver',
      class {
        observe() {}
        unobserve() {}
        disconnect() {}
      }
    ],
    ['IS_REACT_ACT_ENVIRONMENT', true]
  ])
  const previous = new Map<string, PropertyDescriptor | undefined>()
  for (const [name, value] of globals) {
    previous.set(name, Object.getOwnPropertyDescriptor(globalThis, name))
    Object.defineProperty(globalThis, name, { configurable: true, writable: true, value })
  }
  window.HTMLElement.prototype.scrollIntoView = () => {}
  const restore = () => {
    for (const [name, descriptor] of previous) {
      if (descriptor) Object.defineProperty(globalThis, name, descriptor)
      else delete (globalThis as Record<string, unknown>)[name]
    }
  }
  return { window, restore }
}

// GEN-75: the `/` menu follows the caret. At the draft start it offers the provider's commands and
// Skills; after whitespace only Skills. A command becomes the text `/name `, a Skill a pill.
test('the slash menu inserts commands as text, turns Skills into pills and offers Retry by keyboard', async () => {
  const { window, restore } = installDom()
  try {
    const React = await import('react')
    const { createRoot } = await import('react-dom/client')
    const { Composer } = await import('../src/components/composer/composer')
    const { TooltipProvider } = await import('../src/components/ui/tooltip')

    const items: SlashItemView[] = [
      { id: 'command:compact', kind: 'command', token: '/compact', label: 'compact', hint: '<instructions>' },
      { id: 'command:context', kind: 'command', token: '/context', label: 'context' },
      { id: 'skill:code-review', kind: 'skill', token: '/code-review', label: 'code-review', scope: 'User' },
      { id: 'skill:review', kind: 'skill', token: '/review', label: 'review', scope: 'Project' }
    ]
    let menu: SlashMenuView = { items }
    const chosen: string[] = []
    let opened = 0
    let retried = 0
    let setMenu: (next: SlashMenuView) => void = () => {}

    function Harness() {
      const [draft, setDraft] = React.useState('')
      const [skills, setSkills] = React.useState<{ id: string; label: string }[]>([])
      const [shown, setShown] = React.useState(menu)
      setMenu = setShown
      return (
        <TooltipProvider>
          <Composer
            draft={draft}
            onDraftChange={setDraft}
            turn="idle"
            sendMode="send"
            slashMenu={{ ...shown, onOpen: () => opened++ }}
            onChooseSlashItem={(item) => {
              chosen.push(item.id)
              if (item.kind === 'skill')
                setSkills((current) =>
                  current.some((pill) => pill.id === item.id)
                    ? current
                    : [...current, { id: item.id, label: item.label }]
                )
            }}
            skills={skills}
            onRemoveSkill={(id) => setSkills((current) => current.filter((pill) => pill.id !== id))}
            onSend={() => sent++}
            onStop={() => {}}
          />
        </TooltipProvider>
      )
    }

    const container = document.getElementById('root')!
    const root = createRoot(container)
    let sent = 0
    await React.act(async () => root.render(<Harness />))
    const field = () => container.querySelector('textarea')!
    const valueSetter = Object.getOwnPropertyDescriptor(window.HTMLTextAreaElement.prototype, 'value')!.set!
    const type = (text: string, caret = text.length) =>
      React.act(async () => {
        valueSetter.call(field(), text)
        field().setSelectionRange(caret, caret)
        field().dispatchEvent(new window.Event('input', { bubbles: true }))
      })
    const press = (key: string) =>
      React.act(async () => {
        field().dispatchEvent(new window.KeyboardEvent('keydown', { key, bubbles: true, cancelable: true }))
      })
    const options = () => [...container.querySelectorAll('[role="option"]')].map((row) => row.textContent ?? '')
    const headings = () => [...container.querySelectorAll('.menu-label')].map((row) => row.textContent)
    const hint = () => container.querySelector('[data-slot="slash-menu-hint"]')?.textContent
    const pills = () => [...container.querySelectorAll('[aria-label="Skills"] li')].map((pill) => pill.textContent)

    try {
      await type('/')
      assert.deepEqual(headings(), ['Commands', 'Skills'])
      assert.deepEqual(
        [...container.querySelectorAll('[role="group"]')].map(
          (group) => document.getElementById(group.getAttribute('aria-labelledby')!)?.textContent
        ),
        ['Commands', 'Skills'],
        'each heading names its group of rows'
      )
      assert.equal(options().length, 4)
      assert.equal(opened, 1, 'opening the menu asks once for a fresh list')
      assert.equal(hint(), '/compact <instructions>', "the highlighted row's hint is in the footer")
      assert.equal(
        document.getElementById(field().getAttribute('aria-describedby')!)?.textContent,
        '/compact <instructions>',
        'the hint describes the box'
      )
      assert.equal(field().getAttribute('aria-expanded'), 'true')

      for (const modifier of ['shiftKey', 'ctrlKey', 'metaKey', 'altKey']) {
        const key = new window.KeyboardEvent('keydown', {
          key: 'Tab',
          [modifier]: true,
          bubbles: true,
          cancelable: true
        })
        await React.act(async () => {
          field().dispatchEvent(key)
        })
        assert.equal(key.defaultPrevented, false, modifier + ' + Tab stays available for navigation')
        assert.equal(field().value, '/')
        assert.deepEqual(chosen, [])
      }
      const extend = new window.KeyboardEvent('keydown', {
        key: 'ArrowDown',
        shiftKey: true,
        bubbles: true,
        cancelable: true
      })
      await React.act(async () => {
        field().dispatchEvent(extend)
      })
      assert.equal(extend.defaultPrevented, false, 'Shift + Arrow extends the draft selection')
      // A list that changes under the highlight keeps it on its row.
      const highlighted = () => document.getElementById(field().getAttribute('aria-activedescendant')!)?.textContent
      await press('ArrowDown')
      assert.match(highlighted() ?? '', /^\/context/)
      await React.act(async () =>
        setMenu({ items: [{ id: 'command:btw', kind: 'command', token: '/btw', label: 'btw' }, ...items] })
      )
      assert.match(highlighted() ?? '', /^\/context/, 'a row added above does not move the highlight')
      await React.act(async () => setMenu({ items: [items[0]!] }))
      await press('Enter')
      assert.equal(sent, 0, 'a missing selection cannot send')
      assert.equal(field().value, '/', 'a refresh cannot choose a different command')
      // A menu that stays open while its list changes owner (provider, folder or Session) asks
      // for the new list.
      await React.act(async () => setMenu({ items, target: 'claude:/other' }))
      assert.equal(opened, 2, 'the new target is read')

      await type('/re')
      assert.equal(opened, 2, 'typing a query asks no more')
      assert.deepEqual(options(), ['/reviewProject', '/code-reviewUser'], 'names that start with the query come first')

      // A command becomes plain text at the draft start, the caret after its space.
      await type('/comp')
      await press('Enter')
      assert.equal(field().value, '/compact ')
      assert.equal(field().selectionStart, '/compact '.length)
      assert.equal(container.querySelector('[role="listbox"]'), null)

      // Completing an already complete token still moves the caret past the existing space.
      await type('/compact text', 8)
      await press('Tab')
      assert.equal(field().value, '/compact text')
      assert.equal(field().selectionStart, 9)
      await type('/compact text!', 14)
      assert.equal(field().selectionStart, 14, 'the completed token no longer owns the caret')

      // After whitespace only Skills are offered; choosing one removes the query and adds its pill.
      await type('/compact fix the parser /rev')
      assert.deepEqual(headings(), ['Skills'])
      await press('ArrowDown')
      await press('Enter')
      assert.equal(field().value, '/compact fix the parser ')
      assert.deepEqual(pills(), ['code-review'])
      assert.deepEqual(chosen, ['command:compact', 'command:compact', 'skill:code-review'])

      // Removing a pill with the pointer leaves the reader typing in the box.
      const remove = container.querySelector<HTMLButtonElement>('[aria-label="Remove code-review"]')!
      await React.act(async () => remove.focus())
      await React.act(async () => remove.click())
      assert.deepEqual(pills(), [])
      assert.equal(document.activeElement, field(), 'focus returns to the box')

      // A path elsewhere in the text stays quiet; Escape closes the menu for that text only.
      await type('look in /usr/lib')
      assert.equal(container.querySelector('[role="listbox"]'), null)
      await type('/con')
      await press('Escape')
      assert.equal(container.querySelector('[role="listbox"]'), null)
      assert.equal(field().value, '/con', 'Escape leaves the text')
      await type('/cont')
      assert.equal(container.querySelector('[role="listbox"]'), null, 'typing on keeps it closed')
      await type('/s')
      assert.ok(container.querySelector('[role="listbox"]'), 'replacing the query reopens it')
      await press('Escape')
      await type('/s /')
      assert.ok(container.querySelector('[role="listbox"]'), 'a new slash reopens it')

      // A list that could not be read says so in one line, and Retry is an option the keys reach.
      // Retry needs an explicit highlight. Enter alone keeps the draft.
      await React.act(async () =>
        setMenu({ items: [], status: 'Codex could not list its commands.', onRetry: () => retried++ })
      )
      await type('/')
      const status = container.querySelector('[data-slot="slash-menu"] [role="status"]')
      assert.match(status?.textContent ?? '', /could not list/)
      assert.equal(status?.closest('[role="listbox"]'), null, 'the status is announced apart from the rows')
      assert.deepEqual(options(), ['Retry'])
      assert.equal(field().getAttribute('aria-activedescendant'), null)
      await press('Enter')
      assert.equal(retried, 0)
      assert.equal(sent, 0, 'Enter keeps the draft')
      await press('ArrowDown')
      assert.equal(field().getAttribute('aria-activedescendant'), container.querySelector('[role="option"]')!.id)
      await press('Enter')
      assert.equal(retried, 1)
      assert.equal(field().value, '/', 'Retry leaves the text')
      await React.act(async () => setMenu({ items: [], status: 'Loading commands…' }))
      await type('/tool')
      await press('Enter')
      assert.equal(sent, 0)
      await React.act(async () => setMenu({ items }))
      await press('Enter')
      assert.equal(sent, 0, 'no match is not a send')
      await press('Escape')
      await press('Enter')
      assert.equal(sent, 1, 'closing the menu restores sending')
    } finally {
      await React.act(async () => root.unmount())
    }
  } finally {
    restore()
  }
})

// GEN-75: a sent message opens with a `/name` line for each Skill it ran (the owner's choice B); a
// queued message shows the composer's pills, and one that is only a Skill names it once.
test('sent messages name their Skills and queued messages show their pills', async () => {
  const React = await import('react')
  const { renderToStaticMarkup } = await import('react-dom/server')
  const { UserMessage } = await import('../src/components/session-timeline/user-message')
  const { QueuedMessages } = await import('../src/components/composer/queued-messages')
  const { TooltipProvider } = await import('../src/components/ui/tooltip')
  const page = (node: React.ReactNode) =>
    new JSDOM(renderToStaticMarkup(<TooltipProvider>{node}</TooltipProvider>)).window.document
  const pills = (document: Document) =>
    [...document.querySelectorAll('[aria-label="Skills"] li')].map((pill) => pill.textContent)

  const skillLine = (document: Document) => document.querySelector('[data-slot="user-message-skills"]')?.textContent
  const onlySkill = page(
    <UserMessage message={{ text: '', timeLabel: '3:53 PM', delivery: 'sent', skills: ['review', 'ship'] }} />
  )
  assert.equal(skillLine(onlySkill), '/review /ship')
  assert.equal(onlySkill.querySelector('.bg-chat-user-surface')?.textContent, '/review /ship', 'nothing else')

  const withText = page(
    <UserMessage message={{ text: 'focus on errors', timeLabel: '3:53 PM', delivery: 'sent', skills: ['review'] }} />
  )
  assert.equal(skillLine(withText), '/review')
  assert.match(withText.querySelector('.bg-chat-user-surface')?.textContent ?? '', /^\/reviewfocus on errors/)

  const queued = page(
    <QueuedMessages
      messages={[{ id: 'm', text: '', skills: [{ id: 'review', label: 'review' }] }]}
      canSteer={false}
      onSteer={() => {}}
      onDelete={() => {}}
    />
  )
  assert.deepEqual(pills(queued), ['review'])
  assert.doesNotMatch(queued.body.textContent ?? '', /\/review/, 'a Skill-only queued message names it once')
})

// GEN-75: Copy on a sent message copies what its bubble shows, the `/name` line included.
test('copying a sent message with a Skill copies its /name line and its text', async () => {
  const { window, restore } = installDom()
  let copied: string | undefined
  Object.defineProperty(window.navigator, 'clipboard', {
    configurable: true,
    value: {
      async writeText(value: string) {
        copied = value
      }
    }
  })
  try {
    const React = await import('react')
    const { createRoot } = await import('react-dom/client')
    const { UserMessage } = await import('../src/components/session-timeline/user-message')
    const { TooltipProvider } = await import('../src/components/ui/tooltip')
    const container = window.document.getElementById('root')!
    const root = createRoot(container)
    try {
      await React.act(async () =>
        root.render(
          <TooltipProvider>
            <UserMessage
              message={{ text: 'focus on errors', timeLabel: '3:53 PM', delivery: 'sent', skills: ['review'] }}
            />
          </TooltipProvider>
        )
      )
      const copy = container.querySelector<HTMLButtonElement>('button[aria-label="Copy message"]')
      assert.ok(copy, 'a sent message offers Copy')
      await React.act(async () => copy.click())
      assert.equal(copied, '/review\nfocus on errors')
    } finally {
      await React.act(async () => root.unmount())
    }
  } finally {
    restore()
  }
})

test('file mentions replace the caret query, preserve literal names and ignore late workspace results', async () => {
  const { window, restore } = installDom()
  try {
    const React = await import('react')
    const { createRoot } = await import('react-dom/client')
    const { Composer } = await import('../src/components/composer/composer')
    const { TooltipProvider } = await import('../src/components/ui/tooltip')
    const container = window.document.getElementById('root')!
    const root = createRoot(container)
    const sent: string[] = []
    type Paths = import('../src/components/composer/composer-view').MentionPaths
    let finish!: (value: Paths) => void
    const old = new Promise<Paths>((resolve) => {
      finish = resolve
    })
    function Harness({ load }: { load: () => Promise<Paths | null> }) {
      const [draft, setDraft] = React.useState('mail@example.org')
      return (
        <TooltipProvider>
          <Composer
            draft={draft}
            onDraftChange={setDraft}
            turn="idle"
            sendMode="send"
            fileMentions={{ load }}
            onSend={() => sent.push(draft)}
            onStop={() => {}}
          />
        </TooltipProvider>
      )
    }
    const render = (load: () => Promise<Paths | null>) => React.act(async () => root.render(<Harness load={load} />))
    try {
      await render(() => old)
      const field = container.querySelector('textarea')!
      const type = (value: string, at = value.length) =>
        React.act(async () => {
          Object.getOwnPropertyDescriptor(window.HTMLTextAreaElement.prototype, 'value')!.set!.call(field, value)
          field.setSelectionRange(at, at)
          field.dispatchEvent(new window.Event('input', { bubbles: true }))
        })
      const key = (key: string) =>
        React.act(async () => {
          field.dispatchEvent(new window.KeyboardEvent('keydown', { key, bubbles: true, cancelable: true }))
        })
      const rows = () => [...container.querySelectorAll('[role=option]')].map((row) => row.getAttribute('aria-label'))
      assert.equal(field.getAttribute('aria-expanded'), 'false')
      await type('Review @MY please', 10)
      assert.match(container.textContent!, /Finding workspace files/)
      const files = ['a/My.md', 'docs/My [draft] (50%)#1.md']
      let attempts = 0
      await render(async () => (++attempts === 1 ? null : { files, folders: [], partial: false }))
      await React.act(async () => finish({ files: ['old/My.md'], folders: [], partial: false }))
      assert.match(container.textContent!, /Could not list/)
      await key('ArrowDown')
      await key('Enter')
      assert.deepEqual(rows(), files)
      await key('ArrowDown')
      await key('Tab')
      const inserted = 'Review [My \\[draft\\] (50%)#1.md](docs/My%20%5Bdraft%5D%20%2850%25%29%231.md) '
      assert.equal(field.value, inserted + 'please')
      assert.equal(field.selectionStart, inserted.length)
      assert.deepEqual(sent, [])
      await key('Enter')
      assert.deepEqual(sent, [inserted + 'please'])
      await type('@')
      await key('Escape')
      assert.deepEqual(rows(), [])
      await type('literal @missing')
      assert.match(container.textContent!, /No matching files/)
      await type('literal @a/')
      await React.act(async () => container.querySelector<HTMLElement>('[role=option]')!.click())
      assert.equal(field.value, 'literal [My.md](a/My.md) ')
      await type('compare @a/ and @MY', 11)
      const beforeChoice = attempts
      await key('Tab')
      assert.equal(field.value, 'compare [My.md](a/My.md) and @MY')
      assert.equal(field.selectionStart, 'compare [My.md](a/My.md) '.length)
      assert.deepEqual(rows(), [])
      assert.equal(attempts, beforeChoice)

      const many = Array.from({ length: 90 }, (_, i) => `docs/file${i}`)
      await render(async () => ({ files: [...many, 'İ/Docs.md', 'src/myDocs'], folders: ['Docs'], partial: false }))
      await type('@')
      assert.deepEqual(rows(), many.slice(0, 80))
      await type('@DOCS')
      assert.deepEqual(rows(), ['Docs', 'İ/Docs.md', 'src/myDocs', ...many.slice(0, 77)])
      await type('@docs/file89')
      assert.deepEqual(rows(), ['docs/file89'])
    } finally {
      await React.act(async () => root.unmount())
    }
  } finally {
    restore()
  }
})

test('an empty slash menu reaches Manage extensions with Tab and returns to the draft', async () => {
  const { window, restore } = installDom()
  try {
    const React = await import('react')
    const { createRoot } = await import('react-dom/client')
    const { Composer } = await import('../src/components/composer/composer')
    const { TooltipProvider } = await import('../src/components/ui/tooltip')
    const container = window.document.getElementById('root')!
    const root = createRoot(container)
    const managed: [string, boolean][] = []
    function Harness() {
      const [draft, setDraft] = React.useState('/tool')
      return (
        <TooltipProvider>
          <Composer
            draft={draft}
            onDraftChange={setDraft}
            turn="idle"
            sendMode="send"
            slashMenu={{
              items: [],
              status: 'Codex lists no commands or Skills in this folder.',
              onManage: (query, noMatch) => managed.push([query, noMatch])
            }}
            onSend={() => {}}
            onStop={() => {}}
          />
        </TooltipProvider>
      )
    }
    try {
      await React.act(async () => root.render(<Harness />))
      const field = container.querySelector('textarea')!
      await React.act(async () => {
        field.focus()
        field.setSelectionRange(field.value.length, field.value.length)
      })
      const manage = [...container.querySelectorAll('button')].find(
        (button) => button.textContent?.trim() === 'Manage extensions'
      )
      assert.ok(manage)
      const tab = new window.KeyboardEvent('keydown', { key: 'Tab', bubbles: true, cancelable: true })
      await React.act(async () => {
        field.dispatchEvent(tab)
      })
      assert.equal(tab.defaultPrevented, true, 'Tab belongs to the open menu, not draft indentation')
      assert.equal(field.value, '/tool')
      assert.equal(window.document.activeElement, manage)
      assert.ok(container.querySelector('[role="listbox"]'), 'the menu stays open while Manage has focus')
      await React.act(async () => manage.click())
      assert.deepEqual(managed, [['tool', true]])
      const back = new window.KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true })
      await React.act(async () => {
        manage.dispatchEvent(back)
      })
      assert.equal(window.document.activeElement, field)
      assert.equal(field.value, '/tool')
    } finally {
      await React.act(async () => root.unmount())
    }
  } finally {
    restore()
  }
})
