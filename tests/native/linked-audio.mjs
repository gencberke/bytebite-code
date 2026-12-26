import assert from 'node:assert/strict'
import { mkdir, readFile, writeFile } from 'node:fs/promises'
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
export function silentWav(seconds) {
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
  const served = async () => {
    const text = await readFile(join(control, 'audio-ranges.log'), 'utf8').catch(() => '')
    const rows = text
      .trim()
      .split('\n')
      .filter(Boolean)
      .map((line) => {
        const [method, range, status, bytes, size] = line.split(' ')
        return { method, range, status: Number(status), bytes: Number(bytes), size: size === '-' ? null : Number(size) }
      })
    return {
      requests: rows.length,
      bytes: rows.reduce((sum, row) => sum + row.bytes, 0),
      maxPiece: rows.reduce((max, row) => Math.max(max, row.bytes), 0),
      rows
    }
  }
  const idle = await player()
  const idleServed = await served()
  assert.deepEqual([idle.ready, idle.buffered, idleServed.requests], [0, 0, 0], 'nothing is read before Play')
  await shot(app, 'audio-before-play')

  await browser.$('button[aria-label="Play long take.wav"]').click()
  await until(async () => (await player()).time > 0.5, 'the recording plays')
  const started = await player()
  const startedServed = await served()
  assert.ok(Math.abs(started.duration - 1200) < 1, `length ${started.duration}`)
  assert.ok(startedServed.maxPiece <= 1024 * 1024, `each response is bounded to 1 MiB: ${startedServed.maxPiece}`)
  assert.ok(
    startedServed.bytes < recording.length / 2,
    `only part of the recording is read: ${startedServed.bytes} / ${recording.length} bytes (${startedServed.requests} requests, buffered ${started.buffered} s)`
  )

  // Page Up moves 10 steps (10 s) per key; 60 keys jumps halfway across the 20-minute file.
  await browser.execute(() => document.querySelector('[data-slot="chat-audio"] [role="slider"]').focus())
  await browser.keys(Array(60).fill('PageUp'))
  await until(async () => {
    const now = await player()
    return !now.seeking && now.time > 550 && now.time < 1195
  }, 'the recording plays after jumping forward')
  const from = (await player()).time
  if ((await player()).paused) await browser.$('button[aria-label="Play long take.wav"]').click()
  await until(async () => (await player()).time > from + 0.5, 'it keeps playing after a seek')
  const moved = await player()
  const movedServed = await served()
  assert.ok(
    movedServed.bytes < (recording.length * 3) / 4,
    `a seek skips what lies between: ${movedServed.bytes} / ${recording.length} bytes (${movedServed.requests} requests, buffered ${moved.buffered} s)`
  )
  await shot(app, 'audio-playing', { keepFocus: true })

  await browser.$('button[aria-label="Play missing.wav"]').click()
  await until(
    () => browser.execute(() => document.body.textContent.includes('Could not play this file')),
    'a missing file is named'
  )
  assert.equal((await player()).paused, true, 'one recording plays at a time')
  await shot(app, 'audio-missing')
  app.result.audio = { bytes: recording.length, idle, started, moved, startedServed, movedServed }
  app.result.assertions.push('A linked recording reads nothing before Play, seeks in pieces and names a missing file.')
}
