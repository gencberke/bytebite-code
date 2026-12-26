import assert from 'node:assert/strict'
import { mkdir, writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import { until } from './codex-app.mjs'

const reply = [
  'I exported the recording.',
  '',
  '[Long take](out/long%20take.wav)',
  '',
  '[Missing take](out/missing.wav)'
].join('\n')

/** Silence, so the case makes no sound: 8-bit mono at 44.1 kHz. */
function silentWav(seconds) {
  const rate = 44_100
  const samples = rate * seconds
  const wav = Buffer.alloc(44 + samples, 128)
  wav.write('RIFF', 0)
  wav.writeUInt32LE(36 + samples, 4)
  wav.write('WAVEfmt ', 8)
  wav.writeUInt32LE(16, 16)
  wav.writeUInt16LE(1, 20)
  wav.writeUInt16LE(1, 22)
  wav.writeUInt32LE(rate, 24)
  wav.writeUInt32LE(rate, 28)
  wav.writeUInt16LE(1, 32)
  wav.writeUInt16LE(8, 34)
  wav.write('data', 36)
  wav.writeUInt32LE(samples, 40)
  return wav
}

export async function linkedAudio(app, shot) {
  const { browser, control } = app
  await writeFile(
    join(control, 'measure-stream.json'),
    JSON.stringify({ reply, fragments: 2, perTick: 2, intervalMs: 48 })
  )
  await app.setup()
  await mkdir(join(app.workspace, 'out'), { recursive: true })
  const recording = silentWav(1200)
  await writeFile(join(app.workspace, 'out/long take.wav'), recording)
  await app.send('Export the recording.')
  await app.gate('continue')
  await until(async () => (await app.state()) === 'completed', 'reply settled')
  await browser.$('[data-slot="chat-audio"]').waitForDisplayed()

  const player = () =>
    browser.execute(() => {
      const [audio] = document.querySelectorAll('[data-slot="chat-audio"] audio')
      let buffered = 0
      for (let i = 0; i < audio.buffered.length; i++) buffered += audio.buffered.end(i) - audio.buffered.start(i)
      return {
        time: audio.currentTime,
        duration: audio.duration,
        ready: audio.readyState,
        network: audio.networkState,
        seeking: audio.seeking,
        paused: audio.paused,
        buffered,
        error: audio.error?.message
      }
    })
  const idle = await player()
  assert.deepEqual([idle.ready, idle.buffered], [0, 0], 'nothing is read before Play')
  await shot(app, 'audio-before-play')

  await browser.$('button[aria-label="Play long take.wav"]').click()
  await until(async () => (await player()).time > 0.5, 'the recording plays')
  const started = await player()
  assert.ok(Math.abs(started.duration - 1200) < 1, `length ${started.duration}`)
  assert.ok(started.buffered < 600, `only part of the recording is read: ${started.buffered} s`)

  // End moves the thumb to the last position; Page Down comes back from it.
  await browser.execute(() => document.querySelector('[data-slot="chat-audio"] [role="slider"]').focus())
  await browser.keys('End')
  await browser.keys('PageDown')
  await until(async () => {
    const now = await player()
    return !now.seeking && now.time > 1185 && now.time < 1200
  }, 'the recording plays near its end')
  const from = (await player()).time
  if ((await player()).paused) await browser.$('button[aria-label="Play long take.wav"]').click()
  await until(async () => (await player()).time > from + 0.5, 'it keeps playing after a seek')
  const moved = await player()
  assert.ok(moved.buffered < 900, `a seek skips what lies between: ${moved.buffered} s`)
  await shot(app, 'audio-playing', { keepFocus: true })

  await browser.$('button[aria-label="Play missing.wav"]').click()
  await until(
    () => browser.execute(() => document.body.textContent.includes('Could not play this file')),
    'a missing file is named'
  )
  assert.equal((await player()).paused, true, 'one recording plays at a time')
  await shot(app, 'audio-missing')
  app.result.audio = { bytes: recording.length, idle, started, moved }
  app.result.assertions.push('A linked recording reads nothing before Play, seeks in pieces and names a missing file.')
}
