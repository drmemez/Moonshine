import assert from 'node:assert/strict'
import test from 'node:test'
import { runInNewContext } from 'node:vm'
import ts from 'typescript'
import { launcherScript, statements } from './launcher-source.mjs'

const names = ['launchProcess', 'direct3dMissing']
const functions = statements.filter(n => ts.isFunctionDeclaration(n) && names.includes(n.name.text))
assert.equal(functions.length, names.length)
const script = launcherScript(functions.map(n => n.getText().replace(/^export /, '')).join('\n'))

function fixture(missing) {
  const s = {
    started: [], notices: [], runtimesChecked: true, packages: [{ id: 'agility', missing }, { id: 'dlss', missing: ['nvngx_dlss.dll'] }],
    config: { paths: {} }, pathStates: {}, telemetry: {}, updateRevision: 0, refreshed: 0,
    t: String, isBusyProcess: () => false, requiredSetupFailure() {}, pathsReady: () => true, profileChosen: () => true, updateChrome() {},
    flushPendingWrites: async () => {}, setPlayWhenDone() {}, refreshRuntimes: async () => { s.refreshed++ },
    setNotice(text, error, actions) { if (text) s.notices.push({ text, error, actions }) },
    invoke: async (_, { kind }) => { s.started.push(kind) },
  }
  runInNewContext(script, s)
  return s
}

test('Play and Prepare offer the install instead of starting without Direct3D 12', async () => {
  const s = fixture(['D3D12Core.dll', 'LICENSE.txt'])
  for (const kind of ['play', 'shaders']) assert.equal(await s.launchProcess(kind), false)
  assert.deepEqual(s.started, [])
  assert.equal(s.notices[0].actions[0].action, 'install-runtimes')
})

test('files added by hand, a missing licence or an unknown state do not block a start', async () => {
  const added = fixture(['D3D12Core.dll'])
  added.refreshRuntimes = async () => { added.packages[0].missing = [] }
  assert.equal(await added.launchProcess('play'), true)
  assert.equal(await fixture(['LICENSE.txt']).launchProcess('play'), true)
  const unknown = fixture(['D3D12Core.dll'])
  unknown.runtimesChecked = false
  assert.equal(await unknown.launchProcess('shaders'), true)
})
