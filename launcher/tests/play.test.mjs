import assert from 'node:assert/strict'
import test from 'node:test'
import { runInNewContext } from 'node:vm'
import ts from 'typescript'
import { advancedEngineFields, graphicsTabFields, hdrSliderFields, performanceTabFields, postfxFields, upscalingTabFields, worldFields } from '../src/controls.ts'
import { ShaderStats } from '../src/shaderStats.ts'
import { launcherScript, statements } from './launcher-source.mjs'

// Exercise the actual page logic, mocking only the host, storage and queues.
const names = ['getFieldDimState', 'runAction', 'upscalingPresetLabel', 'applyGraphicsPreset', 'applyBestPreset', 'applyLabPreset', 'labPreset', 'applyPreset', 'presetOverrides', 'upscalingPreset', 'graphicsPresets',
  'showFirstRun', 'requiredSetupFailure', 'firstRunReady', 'firstRunPlayHint', 'firstRunSubtitle',
  'matchesPreset', 'graphicsSnapshot', 'settingValue', 'formatChoiceLabel', 'beginPreparation', 'finishPreparation',
  'setPlayWhenDone', 'playWhenDone', 'preparationInputs', 'preparationPaths', 'shadersReady', 'isPlaying',
  'playHeading', 'statusText', 'updateTopbarLiveChip', 'updateActionbar', 'updateShaderDrawer', 'runtimeNote', 'dlssFgStackState',
  'requestPlayAfterFocus', 'renderFactsBarInner', 'applyTuning', 'pcTunings', 'currentTuning', 'tuningFor', 'screenCap', 'gpuTier', 'cpuTier', 'byName', 'gib',
  'goalSettings', 'goalLaunch', 'presetUpscaler', 'memoryFit', 'memoryClass', 'upscalerName', 'matchesPicturePreset', 'displayResolution', 'recommendedGoal', 'applyAutoSetup', 'pickedTuning', 'renderTuningRow',
  'playSummary', 'profileText', 'targetText', 'upscalerText', 'frameGenerationText', 'displayChoice', 'defaultUpscalerMode']
const variables = ['TITLE_CASE', 'profiles', 'snapshotKey', 'snapshot', 'activeInputs', 'preparedInputs', 'launchAfter', 'focusAfterStart',
  'goalLabels', 'goals', 'goalProfiles', 'goalCaps', 'gpuCaps', 'lowCaps', 'capChoices', 'nvidiaTiers', 'amdTiers', 'intelTiers', 'tuningKey', 'tunedKeys']
const parts = statements.filter(node =>
  (ts.isFunctionDeclaration(node) && names.includes(node.name?.text)) ||
  (ts.isVariableStatement(node) && variables.includes(node.declarationList.declarations[0].name.getText())))
assert.equal(parts.length, names.length + variables.length)
const script = launcherScript(parts.map(node => node.getText().replace(/^export /, '')).join('\n'))

function fixture(nvidia = true, intel = false, dlss = nvidia) {
  const elements = {}
  const writes = []
  const state = {
    advancedEngineFields, graphicsTabFields, hdrSliderFields, performanceTabFields, postfxFields, upscalingTabFields, worldFields, elements, writes,
    ready: true, hardwarePending: false, values: { frame_rate: '40' }, pendingSettingWrites: {},
    config: { launch: { console: 'series-s', resolution: '1920x1080' }, paths: { cacheDir: 'cache' } },
    shaderStats: new ShaderStats(), telemetry: { startedAt: 1000 }, Date: { now: () => 11000 },
    setupChecks: [], selectedRuntimes: () => ({ pending: [], recommended: [] }),
    isNvidiaGpu: () => nvidia, hasDlss: () => dlss, isIntelGpu: () => intel, optimizerActive: () => false, compactGpuName: () => 'GPU', refreshSettingsViewPreservingFocus() {},
    el: id => elements[id], icons: { play: 'play', stop: 'stop' }, esc: String, tx: String,
    t: (key, ...values) => key.replace(/\{(\d+)\}/g, (_, index) => values[index]),
    pathsReady: () => true, profileChosen: () => true, getLanguage: () => 'en', formatDuration: ms => String(ms), formatBytes: bytes => (bytes / 2 ** 30).toFixed(1) + ' GiB',
    placeLaunchGroup() {},
    saveConfig: async () => { writes.push('config') },
    flushSettingWrites() { writes.push({ ...state.pendingSettingWrites }); state.pendingSettingWrites = {} },
  }
  runInNewContext(script, state)
  return state
}

test('automatic resolution takes the largest listed size that fits the display, its own shape first', () => {
  const s = fixture()
  s.definitions = new Map([['resolution', { choices: ['3840x2400', '3840x2160', '3440x1440', '2560x1600', '2560x1440', '1920x1200', '1920x1080', '1280x720'] }]])
  for (const [display, picked] of [
    [[3840, 2160], '3840x2160'], [[2560, 1440], '2560x1440'], [[2560, 1600], '2560x1600'], [[3440, 1440], '3440x1440'],
    [[1920, 1080], '1920x1080'], [[1366, 768], '1280x720'], [[5120, 2880], '3840x2160'], [[1024, 768], undefined],
  ]) {
    s.hardware = { display }
    assert.equal(s.displayResolution(), picked, display.join('x'))
  }
  s.hardware = {}
  assert.equal(s.displayResolution(), undefined)
})

test('finishing setup applies the display size and the recommended goal only where nothing was chosen', () => {
  const s = fixture()
  const stored = {}
  s.localStorage = { getItem: key => stored[key] ?? null, setItem: (key, value) => { stored[key] = String(value) } }
  s.boot = { platform: { runnerChoices: [] } }
  s.definitions = new Map([['resolution', { choices: ['3840x2160', '2560x1440', '1920x1080'] }]])
  s.hardware = { gpu: 'NVIDIA GeForce RTX 5080', vramBytes: 16 * 2 ** 30, logicalCores: 32, display: [2560, 1440] }
  s.config.launch.resolution = 'default'
  s.values = {}
  assert.equal(s.recommendedGoal(), 'performance')
  s.applyAutoSetup()
  assert.equal(s.config.launch.resolution, '2560x1440')
  assert.equal(s.writes.splice(0).at(-1).frame_rate, '120')
  assert.equal(s.currentTuning().goal, 'performance')
  // A size or a picture someone already set stays.
  const t = fixture()
  t.boot = { platform: { runnerChoices: [] } }
  t.definitions = s.definitions
  t.hardware = { gpu: 'NVIDIA GeForce GTX 1660', vramBytes: 6 * 2 ** 30, logicalCores: 8, display: [1920, 1080] }
  assert.equal(t.recommendedGoal(), 'balanced')
  t.applyAutoSetup()
  assert.equal(t.config.launch.resolution, '1920x1080')
  assert.deepEqual(t.writes, [])
})

test('setup marks the recommended goal, and Custom keeps the settings when setup finishes', () => {
  const s = fixture()
  const stored = {}
  s.localStorage = { getItem: key => stored[key] ?? null, setItem: (key, value) => { stored[key] = String(value) } }
  s.boot = { platform: { runnerChoices: [] } }
  s.definitions = new Map([['resolution', { choices: ['2560x1440', '1920x1080'] }]])
  s.hardware = { gpu: 'NVIDIA GeForce RTX 5080', vramBytes: 16 * 2 ** 30, logicalCores: 32, display: [2560, 1440] }
  s.config.launch.resolution = 'default'
  s.values = {}
  let row = s.renderTuningRow(true)
  assert.match(row.hint, / · Recommended: Performance$/)
  assert.match(row.control, /id="tuning-performance"[^>]*data-recommended/)
  assert.doesNotMatch(row.control, /id="tuning-balanced"[^>]*data-recommended/)
  assert.match(row.control, /id="tuning-custom"[^>]*aria-checked="false"/)
  assert.equal(s.renderTuningRow().hint, 'GPU · 16 GB · 32 threads')
  assert.doesNotMatch(s.renderTuningRow().control, /tuning-custom/)
  s.applyTuning('custom')
  assert.equal(s.pickedTuning(), 'custom')
  assert.deepEqual(s.writes, [])
  row = s.renderTuningRow(true)
  assert.match(row.control, /id="tuning-custom"[^>]*aria-checked="true"/)
  assert.doesNotMatch(row.control, /aria-checked="true"[^>]*>Performance/)
  assert.match(row.hint, / · Custom$/)
  s.applyAutoSetup()
  assert.equal(s.config.launch.resolution, '2560x1440')
  assert.equal(s.writes.filter(write => write !== 'config').length, 0)
  s.applyTuning('balanced')
  assert.equal(s.pickedTuning(), 'balanced')
  assert.equal(s.currentTuning().goal, 'balanced')
})

test('presets use one batch, preserve resolution and cap, and describe actual GPU choices', () => {
  for (const nvidia of [true, false]) {
    const s = fixture(nvidia)
    for (const [id, mode, draw, density] of [
      ['low', 'performance', '80%', '65%'], ['medium', 'quality', '100%', '75%'],
      ['high', 'quality', '100%', '100%'], ['ultra', 'native', '125%', '100%'],
    ]) {
      s.applyGraphicsPreset(id)
      const [config, batch] = s.writes.splice(0)
      assert.equal(config, 'config')
      assert.equal(s.writes.length, 0)
      assert.equal(batch.frame_generation, 'off')
      assert.equal(batch.frame_generator, undefined)
      assert.equal(batch.upscaler, nvidia ? 'dlss' : 'fsr')
      assert.equal(batch.upscaler_mode, mode)
      assert.equal(batch.draw_scale, draw)
      assert.equal(batch.crowd_density, density)
      assert.equal(batch.traffic_density, density)
      assert.equal(batch.reflex, nvidia ? 'on' : undefined)
      assert.equal(s.config.launch.useMfgUnlocker, undefined)
      assert.equal(s.config.launch.console, ['high', 'ultra'].includes(id) ? 'series-x' : 'series-s')
      assert.equal(s.config.launch.resolution, '1920x1080')
      assert.equal(s.values.frame_rate, '40')
      const selected = s.graphicsPresets().find(s.matchesPreset)
      assert.equal(selected.id, id)
      assert.match(selected.description, nvidia ? /DLSS .* · native frames/ : /FSR .* · native frames/)
      assert.doesNotMatch(selected.description, /FG|2×/)
      assert.ok(selected.description.includes(draw) && selected.description.includes(density))
      assert.doesNotMatch(selected.description, /Gi?B/)
      if (!nvidia) assert.doesNotMatch(selected.description, /Reflex|DLAA|MFG/)
    }
  }
})

test('Intel cards get XeSS in the native-frame presets and in the Settings shortcut', () => {
  const s = fixture(false, true)
  s.applyGraphicsPreset('ultra')
  const batch = s.writes.splice(0).at(-1)
  assert.equal(batch.upscaler, 'xess')
  assert.equal(batch.upscaler_mode, 'native')
  assert.equal(batch.frame_generation, 'off')
  const selected = s.graphicsPresets().find(s.matchesPreset)
  assert.equal(selected.id, 'ultra')
  assert.match(selected.description, /XeSS Native · native frames/)
  s.applyBestPreset()
  assert.deepEqual(s.writes.at(-1), { upscaler: 'xess', upscaler_mode: 'quality', frame_generation: 'off' })
  assert.equal(s.config.launch.frameQueue, 2)
  assert.equal(s.upscalingPresetLabel(false), 'XeSS Quality · native frames · Frame queue limit: 2 frames')
})

test('AMD and Intel cards get the frame queue where NVIDIA gets Reflex, one frame on Competitive', () => {
  const s = fixture(false)
  s.hardware = { gpu: 'AMD Radeon RX 7800 XT', vendorId: 0x1002, vramBytes: 16 * 2 ** 30, logicalCores: 16 }
  s.applyTuning('balanced')
  let batch = s.writes.splice(0).at(-1)
  assert.equal(s.config.launch.frameQueue, 2)
  assert.equal(batch.upscaler, 'fsr')
  assert.equal(batch.reflex, undefined)
  assert.equal(s.currentTuning()?.goal, 'balanced')
  s.applyTuning('competitive')
  batch = s.writes.splice(0).at(-1)
  assert.equal(s.config.launch.frameQueue, 1)
  assert.equal(batch.reflex, undefined)
  assert.equal(s.currentTuning()?.goal, 'competitive')
  assert.ok(s.graphicsPresets().some(s.matchesPicturePreset))
  const nvidia = fixture(true)
  nvidia.hardware = { gpu: 'NVIDIA GeForce RTX 4070', vendorId: 0x10de, vramBytes: 12 * 2 ** 30, logicalCores: 16 }
  nvidia.applyTuning('competitive')
  assert.equal(nvidia.writes.splice(0).at(-1).reflex, 'boost')
  assert.equal(nvidia.config.launch.frameQueue, undefined)
})

test('a scanned goal applies its preset and cap in one batch and reads back until something changes', () => {
  const s = fixture()
  s.hardware = { gpu: 'NVIDIA GeForce RTX 5080', vramBytes: 16 * 2 ** 30, logicalCores: 32 }
  assert.equal(s.pcTunings().map(item => `${item.goal}:${item.profile}@${item.fps}`).join(' '),
    'performance:high@120 balanced:high@90 quality:ultra@60 quiet:high@60 competitive:medium@120 cinematic:ultra@60')
  assert.equal(s.currentTuning(), undefined)
  s.applyTuning('balanced')
  const [config, batch] = s.writes.splice(0)
  assert.equal(config, 'config')
  assert.equal(batch.frame_rate, '90')
  assert.equal(batch.frame_generation, 'off')
  assert.equal(s.config.launch.console, 'series-x')
  assert.equal(s.currentTuning().goal, 'balanced')
  assert.equal(s.playHeading()[1], 'Balanced profile · 90 FPS target · DLSS Quality')
  assert.equal(s.graphicsPresets().find(s.matchesPreset).id, 'high')
  s.applyTuning('performance')
  assert.equal(s.writes.splice(0).at(-1).frame_rate, '120')
  assert.equal(s.currentTuning().goal, 'performance')
  assert.equal(s.config.launch.menuFps, 0)
  s.applyTuning('quiet')
  assert.equal(s.config.launch.menuFps, 60)
  assert.equal(s.currentTuning().goal, 'quiet')
  s.config.launch.menuFps = 0
  assert.equal(s.currentTuning(), undefined)
  s.applyTuning('performance')
  s.writes.splice(0)
  s.values.frame_rate = '60'
  assert.equal(s.currentTuning(), undefined)
  assert.match(s.playHeading()[1], /^Custom profile · 60 FPS target/)
  s.applyTuning('nonsense')
  assert.deepEqual(s.writes, [])
  s.hardwarePending = true
  assert.equal(s.currentTuning(), undefined)
  s.applyTuning('quality')
  assert.deepEqual(s.writes, [])
})

test('when two goals come to the same settings the picked one is shown, and a pinned cap still matches', () => {
  const s = fixture()
  const stored = {}
  s.localStorage = { getItem: key => stored[key] ?? null, setItem: (key, value) => { stored[key] = String(value) } }
  s.hardware = { gpu: 'NVIDIA GeForce GTX 1660', vramBytes: 6 * 2 ** 30, logicalCores: 8 }
  assert.equal(s.pcTunings().map(item => `${item.goal}:${item.profile}@${item.fps}`).join(' '),
    'performance:low@60 balanced:low@60 quality:medium@60 quiet:low@40 competitive:low@60 cinematic:medium@30')
  s.applyTuning('balanced')
  assert.equal(s.currentTuning().goal, 'balanced')
  s.applyTuning('performance')
  assert.equal(s.currentTuning().goal, 'performance')
  s.config.linux = { pins: { frame_rate: '30' } }
  s.writes.splice(0)
  s.applyTuning('quality')
  assert.equal(s.writes.at(-1).frame_rate, undefined)
  assert.equal(s.currentTuning().goal, 'quality')
})

test('battery shows only on a PC with one, and competitive and cinematic set their own extras', () => {
  for (const nvidia of [true, false]) {
    const s = fixture(nvidia)
    const stored = {}
    s.localStorage = { getItem: key => stored[key] ?? null, setItem: (key, value) => { stored[key] = String(value) } }
    s.hardware = { gpu: 'NVIDIA GeForce RTX 4070 Laptop GPU', vramBytes: 8 * 2 ** 30, logicalCores: 16 }
    assert.ok(!s.pcTunings().some(item => item.goal === 'battery'))
    s.hardware.battery = true
    assert.equal(s.pcTunings().find(item => item.goal === 'battery').fps, '30')
    s.applyTuning('battery')
    assert.equal(s.writes.splice(0).at(-1).frame_rate, '30')
    assert.equal(s.currentTuning().goal, 'battery')
    s.applyTuning('competitive')
    const competitive = s.writes.splice(0).at(-1)
    assert.equal(competitive.reflex, nvidia ? 'boost' : undefined)
    assert.equal(competitive.motion_blur, 'off')
    assert.equal(competitive.frame_generation, 'off')
    assert.equal(s.currentTuning().goal, 'competitive')
    assert.equal(s.graphicsPresets().find(s.matchesPicturePreset).id, 'low')
    s.applyTuning('cinematic')
    const cinematic = s.writes.splice(0).at(-1)
    assert.equal(cinematic.motion_blur, 'on')
    assert.equal(cinematic.depth_of_field, 'on')
    assert.equal(cinematic.reflex, nvidia ? 'on' : undefined)
    assert.equal(s.currentTuning().goal, 'cinematic')
    s.values.motion_blur = 'off'
    assert.equal(s.currentTuning(), undefined)
  }
})

test('individual changes clear the preset and the Settings shortcut remains limited to upscaling', () => {
  const s = fixture()
  s.hardwarePending = true
  s.applyGraphicsPreset('ultra')
  assert.deepEqual(s.writes, [])
  s.hardwarePending = false
  s.applyGraphicsPreset('medium')
  for (const [target, key, value] of [[s.config.launch, 'resolution', 'default'], [s.config.launch, 'console', 'series-x'],
    [s.values, 'frame_rate', '60'], [s.values, 'upscaler', 'fsr'], [s.values, 'motion_blur', 'on'], [s.values, 'taa', '0']]) {
    const previous = target[key]
    target[key] = value
    assert.equal(s.graphicsPresets().find(s.matchesPreset), undefined, key)
    if (previous == null) delete target[key]
    else target[key] = previous
    assert.equal(s.graphicsPresets().find(s.matchesPreset).id, 'medium')
  }
  s.applyBestPreset()
  assert.deepEqual(s.writes.at(-1), { upscaler: 'dlss', upscaler_mode: 'quality', frame_generation: 'off', reflex: 'on' })
  assert.equal(s.upscalingPresetLabel(true), 'DLSS Quality · native frames · Reflex on')
})

test('Play when done is consumed once and only a successful current run establishes readiness', () => {
  const s = fixture()
  assert.equal(s.shadersReady(), false)
  assert.equal(s.playHeading()[0], 'Ready to launch')
  assert.match(s.renderFactsBarInner(), /Shaders · Not checked/)
  s.beginPreparation()
  s.setPlayWhenDone(true)
  s.process = { kind: 'shaders', active: false }
  s.shaderStats.ingest('prepared 5/5 shaders (3 cached, 2 newly translated, 3 pipelines, 0 skipped)')
  assert.equal(s.finishPreparation(), true)
  assert.equal(s.shadersReady(), true)
  assert.equal(s.playHeading()[0], 'Ready to launch')
  assert.match(s.renderFactsBarInner(), /Shaders ready/)
  assert.equal(s.playWhenDone(), false)
  assert.equal(s.finishPreparation(), false)
  s.values.depth_of_field = 'off'
  assert.equal(s.shadersReady(), false)
})

test('cancelling, failure, compatibility, incomplete output and changed paths never auto-launch', () => {
  for (const change of [
    s => { s.process.cancelled = true }, s => { s.process.failed = true }, s => { s.stopping = true },
    s => { s.shaderStats.compatibility = true }, s => { s.shaderStats.ingest('PROGRESS 3/10') },
    s => { s.config.paths.cacheDir = 'changed' }, s => { s.config.paths.gameDir = 'changed' },
  ]) {
    const s = fixture()
    s.beginPreparation()
    s.setPlayWhenDone(true)
    s.process = { kind: 'shaders', active: false }
    change(s)
    assert.equal(s.finishPreparation(), false)
    assert.equal(s.playWhenDone(), false)
    assert.equal(s.shadersReady(), false)
  }
})

test('footer has no idle status, can cancel with missing data, and estimates remaining time off Play', () => {
  const s = fixture()
  assert.equal(s.statusText(), '')
  assert.equal(s.playHeading()[0], 'Ready to launch')
  s.firstRunPending = true
  assert.deepEqual([...s.playHeading()], ['Set up Moonshine', 'Moonshine finds most things on its own.'])
  assert.equal(s.statusText(), '')
  s.firstRunPending = false
  s.ready = false
  assert.equal(s.statusText(), 'Finish setup to play')
  s.process = { kind: 'shaders', active: true }
  for (const id of ['topbar-launch', 'launch-more', 'prepare-play', 'shader-progress', 'play-after-label', 'play-after', 'shader-pct', 'shader-eta']) {
    s.elements[id] = { classList: { toggle() {} } }
  }
  s.updateActionbar()
  assert.match(s.elements['topbar-launch'].innerHTML, /Cancel/)
  assert.equal(s.elements['topbar-launch'].disabled, false)
  assert.equal(s.elements['play-after'].disabled, true)
  assert.equal(s.elements['shader-eta'].textContent, 'Estimating…')
  s.shaderStats.ingest('PROGRESS 2/5')
  s.updateActionbar()
  assert.equal(s.elements['shader-pct'].textContent, '40%')
  assert.equal(s.elements['shader-eta'].textContent, 'About 15000 left')
  s.ready = true
  s.process = { kind: 'play', active: true }
  assert.equal(s.playHeading()[1], 'Changes here apply the next time you start the game. Press F10 in game to change settings now.')
  assert.equal(s.statusText(), 'Running · 10000')
  s.process = { kind: 'play', active: false, failed: true, crash: {} }
  assert.deepEqual([...s.playHeading()], ['The game closed unexpectedly', ''])
  s.process.crash = null
  assert.equal(s.playHeading()[0], 'Ready to launch')
})

test('first run keeps a secondary menu and keyboard preparation focuses the checkbox only once', () => {
  for (const moved of [false, true]) {
    const s = fixture()
    const doc = s.document = { body: {} }
    for (const id of ['topbar-launch', 'launch-more', 'prepare-play', 'shader-progress', 'play-after-label', 'play-after']) {
      s.elements[id] = { classList: { toggle(key, on) { this[key] = on } }, focus() { doc.activeElement = this } }
    }
    s.ready = false
    s.updateActionbar()
    assert.equal(s.elements['topbar-launch'].disabled, true)
    assert.equal(s.elements['launch-more'].disabled, false)
    s.ready = true
    s.requestPlayAfterFocus()
    s.starting = true
    s.updateActionbar()
    s.setPlayWhenDone(true)
    s.starting = false
    s.updateActionbar()
    const before = doc.activeElement = moved ? {} : doc.body
    s.process = { active: true, kind: 'shaders' }
    s.updateActionbar()
    assert.equal(doc.activeElement, moved ? before : s.elements['play-after'])
    doc.activeElement = doc.body
    s.updateActionbar()
    assert.equal(doc.activeElement, doc.body)
  }
})

test('busy footer identifies the package and percentage regardless of prior failures', () => {
  const s = fixture()
  s.process = { active: false, failed: true }
  s.runtimeBusy = true
  s.packages = [{ id: 'fsr', title: 'AMD FidelityFX FSR' }]
  s.runtimeProgress = { id: 'fsr', message: 'Downloading', bytes: 6, total: 10 }
  assert.equal(s.statusText(), 'Installing · AMD FidelityFX FSR · 60%')
})

test('inline downloads require a known missing runtime and never offer DLSS on another GPU', () => {
  const s = fixture()
  assert.equal(s.runtimeNote('dlss'), '')
  s.runtimesChecked = true
  s.packages = [{ id: 'xess', status: 'Missing' }]
  s.values.frame_generator = 'dlss'
  assert.equal(s.runtimeNote('dlss'), '')
  s.values.frame_generation = '3x'
  assert.match(s.runtimeNote('dlss'), /data-action="install-dlss-fg"/)
  assert.match(s.runtimeNote('xess'), /data-runtime="xess"/)
  s.packages = ['streamline', 'mfg', 'dlss', 'xess'].map(id => ({ id, status: 'Verified' }))
  assert.equal(s.runtimeNote('dlss'), '')
  assert.equal(s.runtimeNote('xess'), '')
  s.isNvidiaGpu = () => false
  s.packages = [{ id: 'mfg', status: 'Missing' }]
  assert.equal(s.runtimeNote('dlss'), '')
})

test('Play and Settings install only missing components and preserve a custom graphics mix', async () => {
  for (const tab of ['Play', 'Settings']) {
    const s = fixture()
    s.tab = tab
    s.runtimesChecked = true
    s.packages = [{ id: 'dlss', status: 'Verified' }, { id: 'mfg', status: 'Installed' }, { id: 'streamline', status: 'Missing' }]
    s.config.launch.useMfgUnlocker = false
    Object.assign(s.values, {
      frame_generation: '3x', frame_generator: 'dlss', upscaler: 'fsr', upscaler_mode: 'performance', reflex: 'off',
    })
    const before = structuredClone([s.config, s.values])
    const installs = []
    s.installRuntimeIds = async ids => {
      installs.push(...ids)
      for (const pkg of s.packages) if (ids.includes(pkg.id)) pkg.status = 'Verified'
    }
    const note = s.runtimeNote('dlss')
    assert.match(note, /Until they're installed, the game uses FSR/)
    assert.equal(note.match(/data-action="install-dlss-fg"/g)?.length, 1)
    await s.runAction('install-dlss-fg', { dataset: {} })
    assert.deepEqual(installs, ['streamline', 'mfg'])
    assert.deepEqual([s.config, s.values], before)
    assert.deepEqual(s.writes, [])
    assert.equal(s.runtimeNote('dlss'), '')
    await s.runAction('apply-best-preset')
    assert.equal(s.config.launch.useMfgUnlocker, false)
    assert.equal(s.values.frame_generation, 'off')
    assert.equal(s.writes.length, 1)
  }
})

test('N05 presets describe, write and match the effective values with pinned frame generation', () => {
  for (const nvidia of [true, false]) {
    const s = fixture(nvidia)
    s.config.linux = { pins: { frame_generation: 'off' } }
    s.definitions = new Map([['frame_generation', { label: 'Frame generation' }]])
    const feedback = []
    const flush = s.flushSettingWrites
    s.flushSettingWrites = label => { feedback.push(label); flush() }
    s.applyBestPreset()
    s.applyGraphicsPreset('medium')
    const selected = s.graphicsPresets().find(s.matchesPreset)
    assert.equal(selected.id, 'medium')
    for (const text of [selected.description, ...feedback]) {
      assert.doesNotMatch(text, /2[×x]/)
      assert.match(text, /Unchanged by preset · Frame generation: Off/)
    }
    assert.equal(feedback.length, 2)
    for (const changes of s.writes.filter(write => typeof write === 'object')) {
      assert.equal('frame_generation' in changes, false)
      assert.equal(changes.upscaler, nvidia ? 'dlss' : 'fsr')
    }
    assert.equal(s.settingValue('frame_generation'), 'off')
    delete s.config.linux.pins.frame_generation
    s.values.frame_generation = '2x'
    s.applyBestPreset()
    assert.equal(s.settingValue('frame_generation'), 'off')
    assert.doesNotMatch(feedback.at(-1), /2[×x]|MFG/)
  }
})


test('the PortWatch Lab preset sets 1440p upscaled to a 4K output, no frame generation and the Series X picture', () => {
  for (const nvidia of [true, false]) {
    const s = fixture(nvidia)
    s.localStorage = { getItem: () => null, setItem() {} }
    Object.assign(s.values, { frame_generation: '2x', upscaler_mode: 'performance' })
    s.applyLabPreset()
    assert.equal(s.config.launch.resolution, '3840x2160')
    assert.equal(s.config.launch.console, 'series-x')
    const written = s.writes.filter(write => typeof write === 'object').at(-1)
    assert.equal(written.upscaler, nvidia ? 'dlss' : 'fsr')
    assert.equal(written.upscaler_mode, 'quality')
    assert.equal(written.frame_generation, 'off')
    assert.equal(written.frame_rate, '120')
    assert.equal(s.graphicsPresets().find(s.matchesPreset)?.id, 'high')
  }
  // A pinned setting stays where its pin holds it.
  const pinned = fixture()
  pinned.config.linux = { pins: { frame_generation: 'off', frame_rate: '60' } }
  pinned.definitions = new Map([['frame_generation', { label: 'Frame generation' }]])
  const { settings } = pinned.labPreset(true)
  assert.equal('frame_generation' in settings, false)
  assert.equal('frame_rate' in settings, false)
})

test('small cards get presets that fit their memory, and GTX cards get FSR instead of DLSS', () => {
  const s = fixture()
  s.definitions = new Map()
  const at = (gb, gpu = 'NVIDIA GeForce RTX 3050') => {
    s.hardware = { vramBytes: gb * 2 ** 30, gpu }
    return Object.fromEntries(s.graphicsPresets().map(p => [p.id, p]))
  }
  let p = at(4)
  for (const id of ['low', 'medium', 'high', 'ultra']) {
    assert.equal(p[id].launch.console, 'series-s', id)
    assert.equal(p[id].settings.texture_detail, '2 levels down', id)
    assert.equal(p[id].settings.upscaler_mode, 'performance', id)
    assert.equal(p[id].settings.draw_scale, '70%', id)
  }
  p = at(6)
  assert.equal(p.ultra.launch.console, 'series-s')
  assert.equal(p.ultra.settings.texture_detail, '1 level down')
  assert.equal(p.ultra.settings.upscaler_mode, 'balanced')
  assert.equal(p.low.settings.upscaler_mode, 'performance')
  p = at(8)
  assert.equal(p.medium.settings.texture_detail, 'full')
  assert.equal(p.high.launch.console, 'series-x')
  assert.equal(p.high.settings.texture_detail, '1 level down')
  assert.equal(p.ultra.settings.upscaler_mode, 'quality')
  p = at(16)
  assert.equal(p.ultra.settings.texture_detail, 'full')
  assert.equal(p.ultra.settings.upscaler_mode, 'native')
  const gtx = fixture(true, false, false)
  gtx.definitions = new Map()
  gtx.hardware = { vramBytes: 4 * 2 ** 30, gpu: 'NVIDIA GeForce GTX 1050 Ti' }
  for (const preset of gtx.graphicsPresets()) assert.equal(preset.settings.upscaler, 'fsr', preset.id)
  assert.equal(gtx.labPreset(true).settings.upscaler, 'fsr')
})
