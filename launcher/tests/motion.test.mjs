import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import test from 'node:test'

const style = readFileSync(new URL('../src/style.css', import.meta.url), 'utf8').replaceAll('\r\n', '\n')

function block(source, opener) {
  const start = source.indexOf(opener)
  assert.ok(start >= 0, opener)
  let depth = 0
  for (let i = source.indexOf('{', start); i < source.length; i++) {
    if (source[i] === '{') depth++
    else if (source[i] === '}' && --depth === 0) return source.slice(start, i + 1)
  }
  assert.fail('unclosed ' + opener)
}

const declarations = css => [...css.matchAll(/([a-z-]+):\s*([^;{}]+?)\s*!important/g)].map(m => m[1] + ': ' + m[2]).sort()

test('Animations: Off stops what the Windows animation setting stops', () => {
  const windows = block(style, '@media (prefers-reduced-motion: reduce)')
  const off = style.slice(style.indexOf(':root[data-motion="off"] :is('), style.indexOf('}', style.indexOf(':root[data-motion="off"],')) + 1)
  assert.deepEqual(declarations(off), declarations(windows))
  assert.match(off, /:root\[data-motion="off"\] \*::after/)
  assert.match(off, /:is\(\.palette-drawer, \.palette-drawer \*\) \{ transition: none !important; \}/)
})
