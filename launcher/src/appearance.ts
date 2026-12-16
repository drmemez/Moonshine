import { t } from './i18n'
import { state } from './state'
import type { Appearance, Layout } from './types'
import { esc, renderChoices } from './ui'

export const defaultAppearance: Appearance = { layout: 'top', density: 'comfortable', bannerArt: true, openOn: 'play' }

const LAYOUTS: readonly { id: Layout; label: string; description: string; preview: string }[] = [
  {
    id: 'top', label: 'Top bar', description: 'Tabs on top, stats on the right',
    preview: '<i class="pv-logo" style="left:3%;top:7%"></i><i class="pv-line" style="left:9%;top:8%;width:24%"></i><i class="pv-art" style="left:3%;top:19%;width:94%;height:31%"></i><i class="pv-play" style="left:6%;top:39%"></i><i class="pv-rows" style="left:3%;top:55%;width:71%;height:37%"></i><i class="pv-card" style="left:77%;top:55%;width:20%;height:38%"></i>',
  },
  {
    id: 'sidebar', label: 'Sidebar', description: 'Navigation on the left, Play in a bottom bar',
    preview: '<i class="pv-card" style="left:3%;top:6%;width:18%;height:88%"></i><i class="pv-logo" style="left:6%;top:12%"></i><i class="pv-rows" style="left:6%;top:24%;width:12%;height:26%"></i><i class="pv-art" style="left:24%;top:6%;width:73%;height:27%"></i><i class="pv-rows" style="left:24%;top:39%;width:73%;height:35%"></i><i class="pv-play" style="left:86%;top:86%"></i>',
  },
  {
    id: 'focus', label: 'Focus', description: 'Full-window art, settings as quick chips',
    preview: '<i class="pv-art" style="inset:0"></i><i class="pv-logo" style="left:4%;top:7%"></i><i class="pv-line" style="left:74%;top:8%;width:22%"></i><i class="pv-title" style="left:4%;top:62%;width:36%"></i><i class="pv-line" style="left:4%;top:74%;width:48%"></i><i class="pv-play" style="left:4%;top:84%"></i>',
  },
  {
    id: 'panel', label: 'Side panel', description: 'Icons on the left, the game on the right',
    preview: '<i class="pv-logo" style="left:3%;top:8%"></i><i class="pv-dots" style="left:4%;top:24%;height:46%"></i><i class="pv-rows" style="left:12%;top:10%;width:54%;height:70%"></i><i class="pv-card" style="left:71%;top:0;width:29%;height:100%"></i><i class="pv-art" style="left:74%;top:7%;width:23%;height:30%"></i><i class="pv-title" style="left:74%;top:43%;width:17%"></i><i class="pv-play" style="left:74%;top:84%;width:23%"></i>',
  },
]

export function appearance(): Appearance {
  return state.config?.appearance ?? defaultAppearance
}

export function layout(): Layout {
  return appearance().layout
}

export function applyAppearance(): void {
  const root = document.documentElement
  root.dataset.layout = layout()
  root.dataset.density = appearance().density
}

export function appearanceChanged(key: keyof Appearance): boolean {
  return appearance()[key] !== defaultAppearance[key]
}

/** True when the value is a new one. The caller saves it and draws the window again. */
export function setAppearance(key: string, value: string): boolean {
  const next = { ...appearance() }
  if (key === 'layout' && LAYOUTS.some(item => item.id === value)) next.layout = value as Layout
  else if (key === 'density' && (value === 'comfortable' || value === 'compact')) next.density = value
  else if (key === 'bannerArt') next.bannerArt = value === 'show'
  else if (key === 'openOn' && (value === 'play' || value === 'last')) next.openOn = value
  else return false
  if (JSON.stringify(next) === JSON.stringify(appearance())) return false
  state.config.appearance = next
  return true
}

const LAST_TAB_KEY = 'moonshine.lastTab'

export function noteTab(tab: string): void {
  try {
    localStorage.setItem(LAST_TAB_KEY, tab)
  } catch {
    // storage unavailable: the next start opens on Play
  }
}

export function startTab(): string {
  if (appearance().openOn !== 'last') return 'Play'
  try {
    return localStorage.getItem(LAST_TAB_KEY) ?? 'Play'
  } catch {
    return 'Play'
  }
}

function row(key: keyof Appearance, label: string, description: string, current: string, options: { value: string; label: string }[]): string {
  return `<div class="setting-row" data-row-key="${key}">
      <div class="setting-info">
        <div class="setting-label-row"><span class="setting-label">${esc(label)}</span></div>
        <p class="setting-desc">${esc(description)}</p>
      </div>
      <div class="setting-control-cell">${renderChoices('look', key, label, current, options)}</div>
    </div>`
}

export function renderLayoutRows(): string {
  const now = appearance()
  const cards = LAYOUTS.map(item => `
    <button type="button" class="layout-card" role="radio" id="look-layout-${item.id}" data-look="layout" data-look-value="${item.id}"
      aria-checked="${item.id === now.layout}" tabindex="${item.id === now.layout ? 0 : -1}">
      <span class="layout-preview" aria-hidden="true">${item.preview}</span>
      <strong>${esc(t(item.label))}</strong>
      <small>${esc(t(item.description))}</small>
    </button>`).join('')
  return `<div class="setting-row layout-row" data-row-key="layout">
      <div class="setting-info">
        <div class="setting-label-row"><span class="setting-label">${esc(t('Layout'))}</span></div>
        <p class="setting-desc">${esc(t('Choose how Moonshine is arranged. Applies right away.'))}</p>
      </div>
      <div class="layout-cards" role="radiogroup" aria-label="${esc(t('Layout'))}">${cards}</div>
    </div>
    ${row('density', t('Density'), t('Row height and spacing across every page.'), now.density,
    [{ value: 'comfortable', label: 'Comfortable' }, { value: 'compact', label: 'Compact' }])}
    ${row('bannerArt', t('Banner art'), t('Show the game key art behind the title.'), now.bannerArt ? 'show' : 'hide',
    [{ value: 'show', label: 'Show' }, { value: 'hide', label: 'Hide' }])}
    ${row('openOn', t('Open on'), t('The page Moonshine starts on.'), now.openOn,
    [{ value: 'play', label: 'Play' }, { value: 'last', label: 'Last page used' }])}`
}

// The block M, on the 32-unit grid scripts/make-icon.py draws the app icon from.
export const brandMark = `<svg class="wordmark-mark" viewBox="0 0 32 32" aria-hidden="true" data-tauri-drag-region><path d="M3 27V5h6.4L16 15.6 22.6 5H29v22h-6.2V15.4L16 26.2 9.2 15.4V27Z"></path></svg>`
