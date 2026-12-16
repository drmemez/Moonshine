import assert from 'node:assert/strict'
import test from 'node:test'
import { safeStartConfig } from '../src/safe-start.ts'

const config = {
  paths: { gameDir: 'g' },
  launch: { disableNativeMods: false, useMfgUnlocker: true, anisotropy: 16, inputWake: true, antiLag2: true, frameQueue: 1, menuFps: 60 },
}

test('a safe start turns this build\'s additions off for one start and leaves the saved config alone', () => {
  const before = structuredClone(config)
  const safe = safeStartConfig(config, true)
  assert.deepEqual(config, before)
  assert.deepEqual(safe.launch, { disableNativeMods: true, useMfgUnlocker: false, anisotropy: 0, inputWake: false, antiLag2: false, oneDie: false, frameQueue: 0, menuFps: 60 })
  assert.equal(safe.paths, config.paths)
})

test('with no mods loading, a safe start leaves mods as they are, so the pipeline store keeps its identity', () => {
  assert.equal(safeStartConfig(config, false).launch.disableNativeMods, false)
  const off = { ...config, launch: { ...config.launch, disableNativeMods: true } }
  assert.equal(safeStartConfig(off, false).launch.disableNativeMods, true)
})
