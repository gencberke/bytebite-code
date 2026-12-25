/**
 * GEN-62 measurement workloads, in run order. Each runs one or more windows on
 * the staged measurement build and returns named numbers (`metrics`) and the
 * raw samples behind them. `parts` name the metrics that are one step of a
 * larger path; the summary ranks them to show where time goes.
 */
import { controls } from './measurement-controls.mjs'
import { idleWindow } from './measurement-idle-window.mjs'
import { imagePanes } from './measurement-image-panes.mjs'
import { largeDiff } from './measurement-diff.mjs'
import { sidePanelMarkdown } from './measurement-markdown-panel.mjs'
import { memory } from './measurement-memory.mjs'
import { navigation } from './measurement-navigation.mjs'
import { sidebar } from './measurement-sidebar.mjs'
import { scrollBack } from './measurement-scroll-back.mjs'
import { shortReply } from './measurement-short-reply.mjs'
import { send } from './measurement-send.mjs'
import { startup } from './measurement-startup.mjs'
import { reconnect, streamShape } from './measurement-streaming.mjs'

/** Generated stores: written once per series through the engine's commit path. */
export const STORES = {
  base: { sessions: 20, turns: 10, items: 10, textBytes: 2048, seed: 1 },
  history10x: { sessions: 20, turns: 100, items: 10, textBytes: 2048, seed: 2 },
  sessions10x: { sessions: 200, turns: 10, items: 10, textBytes: 2048, seed: 3 },
  stream2000: { sessions: 1, turns: 200, items: 10, textBytes: 2048, seed: 4 }
}

export const WORKLOADS = {
  startup: {
    run: startup,
    measures:
      'Launch to a usable window (engine ready, Sessions listed) on the base, 10x-history and 10x-Session stores, and apart a start that migrates the v6 fixture store',
    stores: ['base', 'history10x', 'sessions10x'],
    parts: [
      /^startup\.\w+\.(launchToHostStartedMs|hostStartedToStoreOpenStartMs|storeOpenMs|storeOpenedToEngineReadyMs|engineReadyToConnectedMs|connectedToUsableMs)$/
    ]
  },
  send: {
    run: send,
    measures:
      'Three sends in new Sessions: click to durable acceptance (own share) split into dispatch, version probe and commit; provider process start and first output apart',
    stores: [],
    parts: [
      /^send\.\d\.(clickToDispatchMs|dispatchToReceivedMs|receivedToVersionProbeMs|versionProbeMs|versionProbeToDurableMs|receivedToDurableMs|durableToShownMs|durableToProviderStartedMs|providerProcessStartMs|providerFirstOutputMs)$/
    ]
  },
  navigation: {
    run: navigation,
    measures:
      'Alternate two Sessions ten times, then visit all 20 of the base store: click to loaded history, reads per selection, retained cache and RSS',
    stores: ['base'],
    parts: [/^navigation\.(alternate|visit)MedianMs$/]
  },
  'navigation-long': {
    run: (options) => navigation(options, 'history10x'),
    measures:
      'The same navigation on the 10x-history store (100 Turns per Session): a day of real work, not the tiny base store',
    stores: ['history10x'],
    parts: [/^navigation\.(alternate|visit)MedianMs$/]
  },
  sidebar: {
    run: sidebar,
    measures:
      'Projects expansion and scrolling at 40%, or three Activity scroll and toggle rounds with recovery at 80%',
    stores: ['sessions10x'],
    parts: []
  },
  'sidebar-scroll': {
    run: (options) => sidebar(options, { scrollOnly: true }),
    measures: 'Activity scroll at 80% with equal rest windows in place of the sidebar hide/show cycles',
    stores: ['sessions10x'],
    parts: []
  },
  'scroll-back': {
    run: scrollBack,
    measures:
      'Scroll the 2,000-item Session from its end to its first Turn and back: frame times, older-page reads, resident history and WebContent memory',
    stores: ['stream2000'],
    parts: [/^scrollBack\.(up|down)\.ms$/]
  },
  'idle-window': {
    run: idleWindow,
    measures: 'Device GPU and battery with the test window closed, open at rest, then closed again',
    stores: [],
    parts: []
  },
  'short-reply': {
    run: shortReply,
    measures: 'Pinned host and WebContent CPU time, WebContent RSS and frame times while a fixed short answer streams',
    stores: [],
    parts: [/^reply\.stream\.(hostCpuMs|webContentCpuMs)$/]
  },
  'covered-reply': {
    run: (options) => shortReply(options, 'during'),
    measures: 'The same short reply under Settings, including catching up after the dialog closes',
    stores: [],
    parts: [/^reply\.stream\.(hostCpuMs|webContentCpuMs)$/]
  },
  'ready-reply': {
    run: (options) => shortReply(options, 'after'),
    measures: 'Settings dismissal over the same working Turn with the complete reply already visible',
    stores: [],
    parts: [/^reply\.settings(FirstFrame|Removed)Ms$/]
  },
  'stream-shape': {
    run: streamShape,
    measures:
      'Longest frame (requestAnimationFrame deltas) while 256 KiB streams into a 2,000-item Session as 4,096 small or 16 large fragments; drawn rows and resident history counted apart',
    stores: ['stream2000'],
    parts: [/^stream\.\w+\.longestFrameMs$/]
  },
  controls: {
    run: controls,
    measures:
      'With three Sessions streaming: two answers and a Stop, click to durable acceptance and to acceptance on screen; provider confirmation apart',
    stores: [],
    parts: [/^controls\.[\w.]+\.(clickToDispatchMs|clickToDurableMs|durableToShownMs|durableToProviderConfirmedMs)$/]
  },
  reconnect: {
    run: reconnect,
    measures:
      'Pause the host receiver until 2,048 fragments overflow the engine broadcast, then resume: time to reconnect and to the exact content, resync count, exact final text',
    stores: [],
    parts: [/^reconnect\.unpauseTo\w+Ms$/]
  },
  memory: {
    run: memory,
    measures:
      'A 5 MiB command output opened and closed five times: host and WebContent RSS at baseline and 60 s after the last close, retained history bytes and DOM nodes',
    stores: [],
    parts: [/^memory\.openToShownMedianMs$/]
  },
  'numbered-output': {
    run: (options) => memory(options, true),
    measures: 'Cold and repeat opens of a 5 MiB numbered log, memory return and layout after narrowing the window',
    stores: [],
    parts: [/^memory\.(firstOpenMs|firstReopenMs|reopenMedianMs|narrow\w+LayoutMs)$/]
  },
  'large-diff': {
    run: largeDiff,
    measures: 'Open, scroll and close the 10,003-row Work diff three times, then observe WebContent RSS for 10 seconds',
    stores: [],
    parts: [/^diff\.(coldOpenToShownMs|reopenToShownMs|longestScrollFrameMs)$/]
  },
  'image-panes': {
    run: imagePanes,
    measures: 'Open, hide and reopen two decoded PNG previews in split Session panes, then observe recovery',
    stores: [],
    parts: []
  },
  'side-panel-markdown': {
    run: sidePanelMarkdown,
    measures:
      'Idle attached Codex runtime + large Markdown file open, Preview toggle (+4 s tail), scroll, focus/Changes tab churn, and close memory settle',
    stores: [],
    parts: [/^markdown\.\w+\.durationMs$/]
  }
}

export const WORKLOAD_IDS = Object.keys(WORKLOADS)
