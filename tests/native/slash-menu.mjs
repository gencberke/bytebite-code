import assert from 'node:assert/strict'
import { mkdir, writeFile } from 'node:fs/promises'
import { dirname, join } from 'node:path'
import { until } from './codex-app.mjs'

// GEN-75: the provider's own commands and Skills in the composer's `/` menu, driven through the
// real app. Each provider case puts a project Skill where its provider reads one, chooses it from
// the menu and sends; the case then reads what reached the provider from its wire trace.

/** A project Skill file the provider (or the app's discovery) finds in the workspace. */
export async function writeProjectSkill(workspace, folder, name = 'fixture-review') {
  const file = join(workspace, folder, name, 'SKILL.md')
  await mkdir(dirname(file), { recursive: true })
  await writeFile(file, `---\nname: ${name}\ndescription: Review with the fixture checklist\n---\nReview the change.\n`)
  return file
}

const field = (app) => app.browser.$('textarea[aria-label="Message"]')
// Each row's token from its own element. WebKit's WebDriver returns a row's text without the line
// breaks between its block lines ("/fixture-reviewReview with the fixture checklistProject" on
// 2026-12-06, while the page's innerText kept them), so a row's first line is not its token.
const tokens = (app) =>
  app.browser
    .$$('[data-slot="slash-menu"] [role="option"] [data-slot="slash-option-token"]')
    .map((token) => token.getText())

/** The menu's row tokens, waiting until `token` is listed. */
export async function slashRows(app, query, token) {
  await field(app).setValue(query)
  return until(
    async () => {
      const listed = (await tokens(app)).map((text) => text.trim())
      return listed.includes(token) && listed
    },
    `${token} listed in the slash menu`,
    45000
  )
}

/** Chooses the highlighted first row with Enter and returns the Skill pills then shown. */
export async function chooseFirstRow(app) {
  await app.browser.keys('Enter')
  return until(async () => {
    const pills = await app.browser.$$('[aria-label="Skills"] li').map((pill) => pill.getText())
    return pills.length > 0 && pills
  }, 'the chosen Skill shows as a pill')
}

/** Chooses `name` from the menu, writes `text` after its pill and sends. */
export async function sendWithSkill(app, name, text, capture) {
  await slashRows(app, `/${name}`, `/${name}`)
  if (capture) await app.capture(`${capture}-menu`)
  assert.deepEqual(await chooseFirstRow(app), [name])
  assert.equal(await field(app).getValue(), '', 'the `/query` left the text')
  await field(app).addValue(text)
  if (capture) await app.capture(`${capture}-pill`)
  const send = app.browser.$('button[aria-label="Send"]')
  await send.waitForEnabled()
  await send.click()
  await until(async () => await app.browser.$('[data-turn-status]').isExisting(), 'the Turn with the Skill started')
  assert.equal((await app.browser.$$('[aria-label="Skills"] li')).length, 0, 'the sent draft leaves its pills')
}
