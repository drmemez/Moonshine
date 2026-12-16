import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { registerHooks } from 'node:module'
import test from 'node:test'

registerHooks({
  resolve(specifier, context, next) {
    return next(specifier.startsWith('.') && !specifier.endsWith('.ts') ? specifier + '.ts' : specifier, context)
  },
})
globalThis.document = { documentElement: { dataset: {} } }
const stored = {}
globalThis.localStorage = { getItem: key => stored[key] ?? null, setItem: (key, value) => { stored[key] = value } }
const look = await import('../src/appearance.ts')
const { state } = await import('../src/state.ts')
const layouts = ['top', 'sidebar', 'focus', 'panel']

test('a config without appearance opens in the top bar layout', () => {
  state.config = {}
  look.applyAppearance()
  assert.deepEqual(document.documentElement.dataset, { layout: 'top', density: 'comfortable' })
  assert.equal(look.startTab(), 'Play')
})

test('only known values are taken, and the same value again is not a change', () => {
  state.config = {}
  assert.equal(look.setAppearance('layout', 'grid'), false)
  assert.equal(look.setAppearance('theme', 'ember'), false)
  assert.equal(look.setAppearance('layout', 'top'), false)
  assert.equal(state.config.appearance, undefined)
  for (const id of layouts.slice(1)) {
    assert.equal(look.setAppearance('layout', id), true)
    look.applyAppearance()
    assert.equal(document.documentElement.dataset.layout, id)
  }
  assert.equal(look.setAppearance('bannerArt', 'hide'), true)
  assert.deepEqual(state.config.appearance, { layout: 'panel', density: 'comfortable', bannerArt: false, openOn: 'play' })
  assert.deepEqual(look.defaultAppearance, { layout: 'top', density: 'comfortable', bannerArt: true, openOn: 'play' })
})

test('Open on returns to the last page only when asked to', () => {
  state.config = {}
  look.noteTab('Mods')
  assert.equal(look.startTab(), 'Play')
  look.setAppearance('openOn', 'last')
  assert.equal(look.startTab(), 'Mods')
})

test('every layout has a card, styles, and a name the backend accepts', () => {
  state.config = {}
  const cards = look.renderLayoutRows()
  const css = readFileSync(new URL('../src/layouts.css', import.meta.url), 'utf8')
  const rust = readFileSync(new URL('../src-tauri/src/config.rs', import.meta.url), 'utf8')
  for (const id of layouts) {
    assert.equal(cards.split(`data-look-value="${id}"`).length, 2, id)
    assert.ok(css.includes(`data-layout="${id}"`), id)
    assert.ok(rust.includes(`"${id}"`), id)
  }
  assert.equal(cards.match(/class="layout-card"[^>]*aria-checked="true"/gs).length, 1)
  assert.doesNotMatch(css, /wordmark-by\s*\{[^}]*display:\s*none/)
})
