import assert from 'node:assert/strict'
import test from 'node:test'
import { Script } from 'node:vm'
import ts from 'typescript'
import { launcherScript, modules } from './launcher-source.mjs'

const file = modules.find(source => source.fileName === 'stability.ts')
const body = file.statements.filter(node => !ts.isImportDeclaration(node) && !ts.isExportDeclaration(node))
const script = new Script(launcherScript(body.map(node => node.getText()).join('\n')), { filename: 'launcher:stability' })

function fixture(stored) {
  const store = new Map(stored === undefined ? [] : [['moonshine.session-outcomes', stored]])
  const state = {
    t: (key, ...args) => key.replace(/\{(\d+)\}/g, (_, at) => String(args[at])),
    localStorage: {
      getItem: key => store.get(key) ?? null,
      setItem: (key, value) => store.set(key, value),
    },
    store,
  }
  script.runInNewContext(state)
  return state
}

const ended = (crash = null, more = {}) => ({ kind: 'play', active: false, startupError: null, crash, ...more })

test('no count before a session ends, then crash-free out of all', () => {
  const s = fixture()
  assert.equal(s.crashFreeSummary(), '')
  s.noteSessionEnd(ended())
  s.noteSessionEnd(ended({ id: 'x' }))
  s.noteSessionEnd(ended())
  assert.equal(s.crashFreeSummary(), '2 of 3 sessions')
})

test('only finished play sessions count', () => {
  const s = fixture()
  s.noteSessionEnd(ended(null, { kind: 'shaders' }))
  s.noteSessionEnd(ended(null, { active: true }))
  s.noteSessionEnd(ended({ id: 'x' }, { startupError: 'agility' }))
  assert.equal(s.crashFreeSummary(), '')
})

test('keeps the last twenty and survives a damaged store', () => {
  const s = fixture('not json')
  assert.equal(s.crashFreeSummary(), '')
  for (let at = 0; at < 25; at++) s.noteSessionEnd(ended(at < 5 ? { id: 'x' } : null))
  assert.equal(s.crashFreeSummary(), '20 of 20 sessions')
  const t = fixture('[{"endedMs":1,"crashed":true},{"endedMs":"2"},null]')
  assert.equal(t.crashFreeSummary(), '0 of 1 sessions')
})
