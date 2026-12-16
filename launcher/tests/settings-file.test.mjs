import assert from 'node:assert/strict'
import test from 'node:test'
import { runInNewContext } from 'node:vm'
import ts from 'typescript'
import { launcherScript, statements } from './launcher-source.mjs'

const names = ['transferSettings', 'toast', 'setTransferring', 'applyImported', 'reportError', 'editProfile']
const variables = ['transferring', 'shortcutError', 'savedProfiles', 'profileDraft', 'profilePick']
const parts = statements.filter(node =>
  (ts.isFunctionDeclaration(node) && names.includes(node.name?.text)) ||
  (ts.isVariableStatement(node) && variables.includes(node.declarationList.declarations[0].name.getText())))
assert.equal(parts.length, names.length + variables.length)
// var, so the test can read and seed the page's own state.
const script = launcherScript(parts.map(node => node.getText().replace(/^export /, '').replace(/^let /, 'var ')).join('\n'))

function fixture({ picked = 'C:/Users/me/Moonshine settings.json', reply, inputs = {}, confirm = true } = {}) {
  const calls = []
  const s = {
    calls, updateInstalling: false, notice: undefined, values: { frame_rate: '60' }, pendingSettingWrites: {},
    config: { language: 'en', launch: { menuFps: 0 }, theme: { preset: 'moonshine', colors: {} }, paths: { gameDir: 'C:/Games/here' } },
    t: (key, ...values) => key.replace(/\{(\d+)\}/g, (_, index) => values[index]),
    el: id => inputs[id],
    esc: String, tx: String,
    confirmAction: async heading => { calls.push(['confirm', heading]); return confirm },
    document: { querySelectorAll: () => [], createElement: () => ({ setAttribute() {}, remove() {} }), body: { append() {} }, activeElement: null },
    window: { setTimeout() {} },
    save: async options => { calls.push(['save', options.defaultPath]); return picked },
    open: async () => { calls.push(['open']); return picked },
    invoke: async (command, args) => {
      calls.push([command, args.path ?? args.name])
      if (reply instanceof Error) throw reply
      return reply
    },
    applyThemeToDocument: theme => calls.push(['theme', theme.preset]),
    saveConfig: async () => calls.push(['config', s.config.launch.menuFps]),
    flushSettingWrites: async () => { calls.push(['settings', { ...s.pendingSettingWrites }]); s.pendingSettingWrites = {} },
    refreshSettingsViewPreservingFocus: () => calls.push(['refresh']),
    setNotice: (error, isError) => { s.notice = isError ? String(error) : undefined },
  }
  runInNewContext(script, s)
  return s
}

const flush = s => async () => s.calls.push(['flush'])
const language = s => async value => s.calls.push(['language', value])

test('export writes what is saved, after pending edits, and a cancelled dialog writes nothing', async () => {
  const s = fixture()
  await s.transferSettings('export', flush(s), language(s))
  assert.deepEqual(s.calls, [['flush'], ['save', 'Moonshine settings.json'], ['export_settings', 'C:/Users/me/Moonshine settings.json']])
  const cancelled = fixture({ picked: null })
  await cancelled.transferSettings('export', flush(cancelled), language(cancelled))
  assert.deepEqual(cancelled.calls.map(call => call[0]), ['flush', 'save'])
  const other = fixture()
  await other.transferSettings('delete', flush(other), language(other))
  assert.deepEqual(other.calls, [])
})

test('import applies the options, theme and game settings, then the language if it differs', async () => {
  const reply = {
    config: { language: 'en', launch: { menuFps: 45 }, theme: { preset: 'chalk', colors: {} }, paths: { gameDir: 'C:/Games/here' } },
    game: { frame_rate: '120', motion_blur: 'default' },
  }
  const s = fixture({ reply })
  s.values.motion_blur = 'on'
  await s.transferSettings('import', flush(s), language(s))
  assert.equal(s.config.launch.menuFps, 45)
  assert.equal(s.config.theme.preset, 'chalk')
  assert.deepEqual(s.values, { frame_rate: '120' })
  assert.deepEqual(s.calls, [
    ['open'], ['flush'], ['import_settings', 'C:/Users/me/Moonshine settings.json'], ['theme', 'chalk'],
    ['config', 45], ['settings', { frame_rate: '120', motion_blur: 'default' }], ['refresh'],
  ])
  const german = fixture({ reply: { ...reply, config: { ...reply.config, language: 'de' } } })
  await german.transferSettings('import', flush(german), language(german))
  assert.deepEqual(german.calls.at(-1), ['language', 'de'])
})

test('a refused file shows its reason and changes nothing', async () => {
  const s = fixture({ reply: new Error('Not a Moonshine settings file.') })
  await s.transferSettings('import', flush(s), language(s))
  assert.equal(s.notice, 'Error: Not a Moonshine settings file.')
  assert.equal(s.config.launch.menuFps, 0)
  assert.deepEqual(s.calls.map(call => call[0]), ['open', 'flush', 'import_settings'])
})

test('a profile is saved under its trimmed name, and an existing one only after the player agrees', async () => {
  const s = fixture({ reply: ['Night'], inputs: { 'profile-name': { value: '  Night ' } } })
  await s.editProfile('save', flush(s), language(s))
  assert.deepEqual(s.calls, [['flush'], ['save_profile', 'Night'], ['refresh']])
  assert.equal(s.profilePick, 'Night')
  assert.equal(s.profileDraft, '')

  const kept = fixture({ reply: ['Night'], inputs: { 'profile-name': { value: 'night' } }, confirm: false })
  kept.savedProfiles = ['Night']
  await kept.editProfile('save', flush(kept), language(kept))
  assert.deepEqual(kept.calls, [['confirm', 'Replace this profile?']])

  const empty = fixture({ inputs: { 'profile-name': { value: '   ', focus() {} } } })
  await empty.editProfile('save', flush(empty), language(empty))
  assert.deepEqual(empty.calls, [])
})

test('loading a profile applies it as an import does, and deleting asks first', async () => {
  const reply = {
    config: { language: 'en', launch: { menuFps: 30 }, theme: { preset: 'ember', colors: {} }, paths: { gameDir: 'C:/Games/here' } },
    game: { frame_rate: '90' },
  }
  const s = fixture({ reply, inputs: { 'profile-pick': { value: 'Night' } } })
  await s.editProfile('load', flush(s), language(s))
  assert.equal(s.config.launch.menuFps, 30)
  assert.deepEqual(s.values, { frame_rate: '90' })
  assert.deepEqual(s.calls.map(call => call[0]), ['flush', 'load_profile', 'theme', 'config', 'settings', 'refresh', 'refresh'])

  const declined = fixture({ inputs: { 'profile-pick': { value: 'Night' } }, confirm: false })
  await declined.editProfile('delete', flush(declined), language(declined))
  assert.deepEqual(declined.calls, [['confirm', 'Delete this profile?']])
  const agreed = fixture({ reply: [], inputs: { 'profile-pick': { value: 'Night' } } })
  await agreed.editProfile('delete', flush(agreed), language(agreed))
  assert.deepEqual(agreed.calls, [['confirm', 'Delete this profile?'], ['delete_profile', 'Night'], ['refresh']])
  assert.deepEqual(agreed.savedProfiles, [])
})
