import assert from 'node:assert/strict'
import { readdirSync, readFileSync, statSync } from 'node:fs'
import { join } from 'node:path'
import test from 'node:test'

// main.ts routes a click by the first data attribute it recognises; data-action comes late in that chain.
// A button with data-action and one of these is routed to the wrong handler and does nothing.
const before = ['data-se', 'data-runner-action', 'data-ui-scale', 'data-look', 'data-motion', 'data-pad-nav', 'data-kb-list',
  'data-kb-cancel', 'data-kb-bind-esc', 'data-kb-capture', 'data-kb-remove', 'data-kb-sprint', 'data-jump-settings',
  'data-settings-tab', 'data-tab', 'data-onboard', 'data-shortcut', 'data-transfer', 'data-launch-profile']

function sources(dir) {
  return readdirSync(dir).flatMap(name => {
    const path = join(dir, name)
    if (statSync(path).isDirectory()) return name === 'locales' ? [] : sources(path)
    return name.endsWith('.ts') ? [path] : []
  })
}

test('no button with data-action carries an attribute the click handler checks first', () => {
  const clashes = []
  for (const file of sources(new URL('../src', import.meta.url).pathname.replace(/^\/(\w:)/, '$1'))) {
    for (const tag of readFileSync(file, 'utf8').match(/<button\b[^>]*>/g) ?? []) {
      if (!/\bdata-action=/.test(tag)) continue
      const hit = before.filter(attr => new RegExp(`\\s${attr}(=|\\s|>|\\$)`).test(tag))
      if (hit.length) clashes.push(`${file}: ${hit.join(', ')}`)
    }
  }
  assert.deepEqual(clashes, [])
})

test('main.ts still checks those attributes before data-action', () => {
  const main = readFileSync(new URL('../src/main.ts', import.meta.url), 'utf8')
  const action = main.indexOf('button.dataset.action)')
  assert.ok(action > 0)
  assert.ok(main.indexOf('button.dataset.launchProfile') < action)
  assert.doesNotMatch(main.slice(0, action), /button\.dataset\.profile\b/)
})

test('every data-action written in a page has a case in the shell action switch', () => {
  const root = new URL('../src', import.meta.url).pathname.replace(/^\/(\w:)/, '$1')
  const actions = new Set(sources(root).flatMap(file => [...readFileSync(file, 'utf8').matchAll(/data-action="([a-z0-9-]+)"/g)].map(m => m[1])))
  const shell = readFileSync(join(root, 'shell.ts'), 'utf8')
  const cases = new Set([...shell.matchAll(/case '([a-z0-9-]+)':/g)].map(m => m[1]))
  assert.deepEqual([...actions].filter(a => !cases.has(a)), [])
})
