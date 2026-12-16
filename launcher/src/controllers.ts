import { invoke } from '@tauri-apps/api/core'
import { icons } from './controls'
import { t } from './i18n'
import { state } from './state'
import type { Controller } from './types'
import { esc } from './ui'
import { views } from './views'

let reading: Promise<void> | null = null

// The list is Windows' own, so it is read on demand rather than watched.
export function refreshControllers(): Promise<void> {
  reading ??= invoke<Controller[]>('list_controllers')
    .then(list => { state.controllers = list }, () => { state.controllers = [] })
    .finally(() => {
      reading = null
      if (state.tab === 'Settings') views.refreshSettingsViewPreservingFocus()
    })
  return reading
}

export function watchControllers(): void {
  const changed = () => { if (state.controllers !== undefined) void refreshControllers() }
  window.addEventListener('gamepadconnected', changed)
  window.addEventListener('gamepaddisconnected', changed)
}

export function renderControllers(): string {
  if (state.controllers === undefined) void refreshControllers()
  const list = state.controllers ?? []
  const rows = list.map(pad => `<li class="pad-entry" data-family="${pad.family}">
      <strong>${esc(pad.name)}</strong><span>${esc(pad.bluetooth ? t('Bluetooth') : t('USB'))}</span></li>`).join('')
  const sony = list.some(pad => pad.family === 'playstation')
  const note = state.controllers === undefined
    ? t('Looking for controllers…')
    : !list.length
      ? t('No controller found. Connect one by USB or Bluetooth, then click Refresh.')
      : sony
        ? t('PlayStation controllers are read directly, with no Steam Input or DS4Windows needed. In game, the button prompts show PlayStation symbols while you use one.')
        : t('In game, the button prompts follow what you used last: the controller’s buttons, or your keys.')
  return `<div class="pad-status" role="status">
    <div class="pad-status-head">
      <span class="setting-label">${esc(t('Connected controllers'))}</span>
      <button type="button" class="btn sm" data-action="controllers-refresh">${icons.refresh}${esc(t('Refresh'))}</button>
    </div>
    ${rows ? `<ul class="pad-list">${rows}</ul>` : ''}
    <p class="setting-desc">${esc(note)}</p>
  </div>`
}
