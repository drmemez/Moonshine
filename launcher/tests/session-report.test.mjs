import assert from 'node:assert/strict'
import test from 'node:test'
import { runInNewContext } from 'node:vm'
import ts from 'typescript'
import { launcherScript, statements } from './launcher-source.mjs'
import { steadyCap } from '../src/steady-cap.ts'

const names = ['sessionStrip', 'renderSessionInner', 'renderSessionCard']
const parts = statements.filter(node =>
  (ts.isFunctionDeclaration(node) && names.includes(node.name?.text)) ||
  (ts.isVariableStatement(node) && node.declarationList.declarations[0].name.getText() === 'causes' &&
    node.getSourceFile().fileName === 'session-report.ts'))
assert.equal(parts.length, names.length + 1)
const script = launcherScript(parts.map(node => node.getText()).join('\n'))

function fixture(values = {}) {
  const format = (key, ...values) => key.replace(/\{(\d+)\}/g, (_, index) => values[index])
  const state = {
    t: format, tx: format, esc: text => String(text).replace(/</g, '&lt;'), getLanguage: () => 'en',
    formatDuration: ms => `${Math.round(ms / 1000)}s`, steadyCap, settingValue: key => values[key] ?? 'default',
    config: { launch: { sessionReport: true, vsync: false, allowTearing: true } }, session: null,
  }
  runInNewContext(script, state)
  return state
}

const report = {
  endedMs: Date.UTC(2026, 11, 16, 20, 0), seconds: 1800, frames: 216000, avgFps: 119.6, lowFps: 96.2, medianMs: 8.3,
  capped: 0.92, late: 14, causes: { pipelines: 9, gpu: 3, translation: 0, game: 2 }, minutes: [5, 0, 9], playKnown: true,
}

test('the last session shows the benchmark figures, its late frames by cause and advice for the commonest', () => {
  const state = fixture()
  const html = state.renderSessionInner(report)
  for (const text of ['1800s', '120 FPS', '96 FPS', '14', 'median frame time of 8.3 ms', 'pace in 92% of frames']) {
    assert.ok(html.includes(text), text)
  }
  assert.ok(html.includes('Pipeline builds <b>9</b>'))
  assert.ok(html.includes('Graphics card <b>3</b>'))
  assert.ok(!html.includes('Graphics translation'))
  assert.ok(html.includes('waited for graphics pipelines'))
  assert.ok(!html.includes('cannot tell menus from play'))
  assert.equal(html.split('<rect').length, 3)
})

test('a session without late frames gives no strip and no advice, and unknown play is said', () => {
  const state = fixture()
  const html = state.renderSessionInner({
    ...report, late: 0, causes: { pipelines: 0, gpu: 0, translation: 0, game: 0 }, minutes: [0], playKnown: false,
  })
  assert.ok(!html.includes('<svg'))
  assert.ok(!html.includes('session-advice'))
  assert.ok(!html.includes('session-causes'))
  assert.ok(html.includes('cannot tell menus from play'))
})

test('a tie goes to the cause listed first, and the card hides when off or empty', () => {
  const state = fixture()
  const html = state.renderSessionInner({ ...report, causes: { pipelines: 0, gpu: 4, translation: 4, game: 4 } })
  assert.ok(html.includes('waited on the graphics card'))
  assert.ok(state.renderSessionCard().includes(' hidden'))
  state.session = report
  assert.ok(!state.renderSessionCard().includes(' hidden'))
  state.config.launch.sessionReport = false
  assert.ok(state.renderSessionCard().includes(' hidden'))
})

test('the graphics card\'s readings show when the driver gave them, each on its own', () => {
  const state = fixture()
  assert.ok(!state.renderSessionInner(report).includes('session-gpu'))
  const both = state.renderSessionInner({ ...report, gpu: { avgWatts: 182.4, maxWatts: 241.6, avgCelsius: 62.5, maxCelsius: 68 } })
  assert.ok(both.includes('drew 182 W on average and 242 W at most.'))
  assert.ok(both.includes('ran at 63 °C on average and 68 °C at most.'))
  const heat = state.renderSessionInner({ ...report, gpu: { avgWatts: null, maxWatts: null, avgCelsius: 50, maxCelsius: 55 } })
  assert.ok(!heat.includes(' W '))
  assert.ok(heat.includes('50 °C'))
})

test("a cap out of the PC's reach gets the lower cap it holds, one click away", () => {
  const slow = { ...report, medianMs: 10.5 }
  const html = fixture({ frame_rate: '120' }).renderSessionInner(slow)
  assert.ok(html.includes('A typical frame came at about 95 FPS, under the 120 FPS cap. A 60 FPS cap is within'))
  assert.ok(html.includes('data-action="session-cap" data-fps="60">Set the cap to 60 FPS</button>'))
  assert.ok(!fixture({ frame_rate: '120' }).renderSessionInner(report).includes('session-cap'))
  assert.ok(!fixture({ frame_rate: '60' }).renderSessionInner(slow).includes('session-cap'))
  const synced = fixture({ frame_rate: '120' })
  synced.config.launch.vsync = true
  assert.ok(!synced.renderSessionInner(slow).includes('session-cap'))
  const composed = fixture({ frame_rate: '120' })
  composed.config.launch.allowTearing = false
  assert.ok(!composed.renderSessionInner(slow).includes('session-cap'))
  const pinned = fixture({ frame_rate: '120' })
  pinned.config.linux = { pins: { frame_rate: '120' } }
  assert.ok(!pinned.renderSessionInner(slow).includes('session-cap'))
})
