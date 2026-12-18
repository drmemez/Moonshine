import { settingsTabs } from './controls'
import { t } from './i18n'
import { highlighted, matchesTerms, searchTerms } from './pages/settings/search'
import type { SettingsTab, Tab } from './types'
import { esc } from './ui'

type Item = { label: string; kind: string; run: () => void }

export interface QuickFindHooks {
  selectTab: (tab: Tab) => void
  showSettings: (tab: SettingsTab | null, search: string) => void
  runAction: (name: string) => void
}

const PAGES: Tab[] = ['Play', 'Saves', 'Mods', 'Settings', 'System', 'Logs']

// Each action opens its page first, so its result shows where it belongs.
const ACTIONS: [label: string, action: string, page: Tab][] = [
  ['Play', 'hero-play', 'Play'],
  ['Prepare shaders and play', 'prepare-play', 'Play'],
  ['Apply recommended settings for this PC', 'apply-best-preset', 'Settings'],
  ['Fix every PC setup problem', 'setup-apply-all', 'System'],
  ['Check the PC setup again', 'setup-recheck', 'System'],
  ['Save support file', 'support-file', 'Logs'],
  ['Copy diagnostics', 'copy-diagnostics', 'Logs'],
  ['Open Logs Folder', 'open-logs', 'Logs'],
  ['Check for updates', 'check-update', 'System'],
  ['Go back to an earlier version', 'previous-versions', 'System'],
]

function items(hooks: QuickFindHooks): Item[] {
  return [
    ...PAGES.map(tab => ({ label: t(tab), kind: t('Page'), run: () => hooks.selectTab(tab) })),
    ...settingsTabs.map(section => ({ label: t(section.label), kind: t('Settings'), run: () => hooks.showSettings(section.id, '') })),
    ...ACTIONS.map(([label, action, page]) => ({
      label: t(label),
      kind: t('Action'),
      run: () => {
        hooks.selectTab(page)
        hooks.runAction(action)
      },
    })),
  ]
}

/** What Ctrl+K lists for a query: matching pages, sections and actions, then a search of every setting. */
export function quickFindResults(query: string, hooks: QuickFindHooks): Item[] {
  const terms = searchTerms(query)
  const found = terms.length ? items(hooks).filter(item => matchesTerms([item.label, item.kind], terms)) : items(hooks)
  if (query.trim()) {
    found.push({ label: t('Search settings for “{0}”', query.trim()), kind: t('Settings'), run: () => hooks.showSettings(null, query.trim()) })
  }
  return found.slice(0, 12)
}

let dialog: HTMLDialogElement | null = null

export function openQuickFind(hooks: QuickFindHooks): void {
  dialog?.remove()
  const box = document.createElement('dialog')
  box.className = 'quickfind'
  box.setAttribute('aria-label', t('Find anything'))
  box.innerHTML = `<input type="search" class="input quickfind-input" placeholder="${esc(t('Find a page, setting or action…'))}" aria-controls="quickfind-list" autocomplete="off">
    <ul class="quickfind-list" id="quickfind-list" role="listbox"></ul>
    <p class="quickfind-hint">${esc(t('↑ ↓ to move, Enter to open, Esc to close'))}</p>`
  document.body.append(box)
  dialog = box
  const input = box.querySelector<HTMLInputElement>('input')!
  const list = box.querySelector<HTMLUListElement>('ul')!
  let results: Item[] = []
  let index = 0
  const close = () => {
    box.close()
    box.remove()
    if (dialog === box) dialog = null
  }
  const draw = () => {
    results = quickFindResults(input.value, hooks)
    index = Math.min(index, Math.max(0, results.length - 1))
    const terms = searchTerms(input.value)
    list.innerHTML = results.map((item, i) => `<li role="option" id="quickfind-${i}" aria-selected="${i === index}" data-i="${i}">
      <span class="quickfind-label">${highlighted(item.label, terms)}</span><span class="quickfind-kind">${highlighted(item.kind, [])}</span></li>`).join('')
    input.setAttribute('aria-activedescendant', results.length ? `quickfind-${index}` : '')
    list.querySelector('[aria-selected="true"]')?.scrollIntoView({ block: 'nearest' })
  }
  const choose = (i: number) => {
    const item = results[i]
    if (!item) return
    close()
    item.run()
  }
  input.addEventListener('input', () => {
    index = 0
    draw()
  })
  box.addEventListener('keydown', event => {
    if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
      event.preventDefault()
      const step = event.key === 'ArrowDown' ? 1 : -1
      index = (index + step + results.length) % Math.max(1, results.length)
      draw()
    } else if (event.key === 'Enter') {
      event.preventDefault()
      choose(index)
    }
  })
  box.addEventListener('close', () => close())
  box.addEventListener('click', event => {
    if (event.target === box) return close()
    const row = (event.target as Element).closest<HTMLElement>('[data-i]')
    if (row) choose(Number(row.dataset.i))
  })
  draw()
  box.showModal()
  input.focus()
}
