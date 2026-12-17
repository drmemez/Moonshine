import { invoke } from '@tauri-apps/api/core'
import { open, save } from '@tauri-apps/plugin-dialog'
import { createDesktopShortcut, removeDesktopShortcut, type CreateShortcutResult, type RemoveShortcutResult } from '../api/launcherShell'
import { confirmAction } from '../confirm'
import { applyThemeToDocument } from '../palette'
import { flashSaved, setNotice } from '../feedback'
import { t } from '../i18n'
import { flushSettingWrites, saveConfig } from '../persistence'
import { el, tx } from '../render'
import { state } from '../state'
import type { Bindings, Config, Values } from '../types'
import { esc, renderSwitch } from '../ui'
import { views } from '../views'
import { persistBindings, refreshBindings } from './keybinds'

let savingWindowState: boolean | undefined
let editingShortcut = false
let shortcutError: typeof state.notice
let transferring = false
let savedProfiles: string[] | undefined
let listingProfiles = false
let profileDraft = ''
let profilePick = ''

type Imported = { config: Config; game: Values; keys?: Bindings | null }

export function renderLauncherRows(): string {
  const checked = savingWindowState ?? state.config.rememberWindowState ?? true
  const disabled = editingShortcut ? ' disabled' : ''
  return `
    <div class="setting-row" data-row-key="rememberWindowState">
      <div class="setting-info">
        <label class="setting-label" for="launcher-rememberWindowState">${tx('Remember window size and maximized state')}</label>
        <p class="setting-desc">${tx('Opens Moonshine at the size you left it.')}</p>
      </div>
      <div class="setting-control-cell">
        ${renderSwitch('launcher', 'rememberWindowState', 'Remember window size and maximized state', checked, savingWindowState !== undefined)}
      </div>
    </div>
    ${state.boot?.platform?.shortcut === false ? '' : `<div class="setting-row" data-row-key="desktopShortcut">
      <div class="setting-info">
        <span class="setting-label" id="shortcut-label">${tx('Desktop shortcut')}</span>
        <p class="setting-desc">${tx('One click starts the game with these settings, without opening Moonshine.')}</p>
      </div>
      <div class="setting-control-cell shortcut-actions" role="group" aria-labelledby="shortcut-label">
        <button type="button" class="btn sm" id="shortcut-create" data-shortcut="create"${disabled}>${tx('Create shortcut')}</button>
        <button type="button" class="btn sm ghost" id="shortcut-remove" data-shortcut="remove"${disabled}>${tx('Remove shortcut')}</button>
      </div>
    </div>`}
    <div class="setting-row" data-row-key="settingsFile">
      <div class="setting-info">
        <span class="setting-label" id="settings-file-label">${tx('Settings file')}</span>
        <p class="setting-desc">${tx('Carry Moonshine\'s and the game\'s settings and your key binds to a new install or another PC. Folders stay as they are.')}</p>
      </div>
      <div class="setting-control-cell shortcut-actions" role="group" aria-labelledby="settings-file-label">
        <button type="button" class="btn sm" id="settings-export" data-transfer="export"${transferring ? ' disabled' : ''}>${tx('Export…')}</button>
        <button type="button" class="btn sm ghost" id="settings-import" data-transfer="import"${transferring ? ' disabled' : ''}>${tx('Import…')}</button>
      </div>
    </div>
    ${renderProfilesRow()}`
}

function renderProfilesRow(): string {
  if (savedProfiles === undefined) void listProfiles()
  const names = savedProfiles ?? []
  if (!names.includes(profilePick)) profilePick = names[0] ?? ''
  const busy = transferring ? ' disabled' : ''
  const none = names.length ? '' : ' disabled'
  const options = names.length
    ? names.map(name => `<option value="${esc(name)}"${name === profilePick ? ' selected' : ''}>${esc(name)}</option>`).join('')
    : `<option value="">${tx('No saved profiles')}</option>`
  return `<div class="setting-row" data-row-key="savedProfiles">
      <div class="setting-info">
        <span class="setting-label" id="profiles-label">${tx('Saved profiles')}</span>
        <p class="setting-desc">${tx('Keep Moonshine\'s and the game\'s settings under a name, and switch back to them in one go.')}</p>
      </div>
      <div class="setting-control-cell profile-actions" role="group" aria-labelledby="profiles-label">
        <div class="profile-line">
          <input type="text" class="input" id="profile-name" data-profile-name="1" maxlength="40" spellcheck="false" value="${esc(profileDraft)}" placeholder="${esc(t('Profile name'))}" aria-label="${esc(t('Profile name'))}"${busy}>
          <button type="button" class="btn sm" id="profile-save" data-launch-profile="save"${busy}>${tx('Save profile')}</button>
        </div>
        <div class="profile-line">
          <select class="select-native" id="profile-pick" data-profile-pick="1" aria-label="${esc(t('Saved profiles'))}"${none || busy}>${options}</select>
          <button type="button" class="btn sm" id="profile-load" data-launch-profile="load"${none || busy}>${tx('Load')}</button>
          <button type="button" class="btn sm ghost" id="profile-delete" data-launch-profile="delete"${none || busy}>${tx('Delete')}</button>
        </div>
      </div>
    </div>`
}

async function listProfiles(): Promise<void> {
  if (listingProfiles) return
  listingProfiles = true
  try {
    savedProfiles = await invoke<string[]>('list_profiles')
  } catch {
    savedProfiles = []
  } finally {
    listingProfiles = false
  }
  if (state.tab === 'Settings') views.refreshSettingsViewPreservingFocus()
}

export function noteProfileInput(target: HTMLInputElement | HTMLSelectElement): boolean {
  if (target.dataset.profileName) profileDraft = target.value
  else if (target.dataset.profilePick) profilePick = target.value
  else return false
  return true
}

async function applyImported(imported: Imported, changeLanguage: (value: string) => Promise<void>, done: string): Promise<void> {
  const language = imported.config.language
  state.config.launch = imported.config.launch
  state.config.theme = imported.config.theme
  const moved = JSON.stringify(imported.config.appearance) !== JSON.stringify(state.config.appearance)
  state.config.appearance = imported.config.appearance
  applyThemeToDocument(state.config.theme)
  for (const [key, value] of Object.entries(imported.game)) {
    state.pendingSettingWrites[key] = value
    if (value === 'default') delete state.values[key]
    else state.values[key] = value
  }
  await saveConfig()
  await flushSettingWrites(done)
  if (imported.keys) await applyImportedKeys(imported.keys, done)
  if (language !== state.config.language) await changeLanguage(language)
  else if (moved) views.remount()
  else views.refreshSettingsViewPreservingFocus()
}

// The file's keys replace this PC's through the Keybinds tab's own save, which
// keeps bindings.ini's on/off switch and refuses to write over newer edits.
async function applyImportedKeys(keys: Bindings, done: string): Promise<void> {
  if (!state.bindingsSource) await refreshBindings()
  if (!state.bindingsSource) return
  state.bindingsState = { ...keys, enabled: state.bindingsState?.enabled ?? keys.enabled }
  await persistBindings(done)
}

function setTransferring(disabled: boolean): void {
  transferring = disabled
  for (const node of document.querySelectorAll<HTMLButtonElement | HTMLInputElement | HTMLSelectElement>('[data-transfer], [data-profile], #profile-name, #profile-pick')) {
    node.disabled = disabled || (!savedProfiles?.length && (node.id === 'profile-pick' || node.id === 'profile-load' || node.id === 'profile-delete'))
  }
}

function reportError(error: unknown): void {
  setNotice(error, true)
  shortcutError = state.notice
  el('notice')?.scrollIntoView({ block: 'nearest' })
}

// Saving writes what is saved, so pending edits go first; loading is an
// import from the profiles folder.
export async function editProfile(
  action: string,
  flush: () => Promise<void>,
  changeLanguage: (value: string) => Promise<void>,
): Promise<void> {
  if (transferring || state.updateInstalling || !['save', 'load', 'delete'].includes(action)) return
  const name = action === 'save' ? (el<HTMLInputElement>('profile-name')?.value ?? profileDraft).trim() : (el<HTMLSelectElement>('profile-pick')?.value ?? profilePick)
  if (!name) {
    if (action === 'save') el('profile-name')?.focus()
    return
  }
  const quoted = `<p>${esc(name)}</p>`
  const existing = savedProfiles?.find(other => other.toLowerCase() === name.toLowerCase())
  if (action === 'save' && existing && !(await confirmAction(t('Replace this profile?'), quoted + `<p>${tx('It is saved again with the settings in use now.')}</p>`, t('Replace')))) return
  if (action === 'delete' && !(await confirmAction(t('Delete this profile?'), quoted + `<p>${tx('The settings in use now stay as they are.')}</p>`, t('Delete')))) return
  setTransferring(true)
  if (shortcutError && state.notice === shortcutError) setNotice()
  try {
    if (action === 'save') {
      await flush()
      savedProfiles = await invoke<string[]>('save_profile', { config: state.config, name })
      profileDraft = ''
      profilePick = savedProfiles.find(other => other.toLowerCase() === name.toLowerCase()) ?? name
      toast(t('Profile saved'))
    } else if (action === 'delete') {
      savedProfiles = await invoke<string[]>('delete_profile', { name })
      toast(t('Profile deleted'))
    } else {
      await flush()
      const imported = await invoke<Imported>('load_profile', { config: state.config, name })
      await applyImported(imported, changeLanguage, t('Profile loaded'))
      toast(t('Profile loaded'))
    }
  } catch (error) {
    reportError(error)
  } finally {
    transferring = false
    views.refreshSettingsViewPreservingFocus()
    if (document.activeElement === document.body) el('profile-' + action)?.focus({ preventScroll: true })
  }
}

function toast(text: string): void {
  el('shortcut-toast')?.remove()
  const node = document.createElement('div')
  node.id = 'shortcut-toast'
  node.setAttribute('role', 'status')
  document.body.append(node)
  node.textContent = text
  window.setTimeout(() => node.remove(), 3200)
}

// Export writes what is saved, so pending edits go first. Import keeps this
// PC's folders; the backend drops any value this build does not take.
export async function transferSettings(
  action: string,
  flush: () => Promise<void>,
  changeLanguage: (value: string) => Promise<void>,
): Promise<void> {
  if (transferring || state.updateInstalling || (action !== 'export' && action !== 'import')) return
  const filters = [{ name: t('Moonshine settings'), extensions: ['json'] }]
  const disable = setTransferring
  disable(true)
  if (shortcutError && state.notice === shortcutError) setNotice()
  try {
    if (action === 'export') {
      await flush()
      const path = await save({ defaultPath: 'Moonshine settings.json', filters })
      if (!path) return
      await invoke<void>('export_settings', { config: state.config, path })
      toast(t('Settings exported'))
      return
    }
    const path = await open({ multiple: false, directory: false, filters })
    if (typeof path !== 'string') return
    await flush()
    const imported = await invoke<Imported>('import_settings', { config: state.config, path })
    await applyImported(imported, changeLanguage, t('Settings imported'))
    toast(t('Settings imported'))
  } catch (error) {
    reportError(error)
  } finally {
    disable(false)
    if (document.activeElement === document.body) el('settings-' + action)?.focus({ preventScroll: true })
  }
}

export async function setWindowPreference(input: HTMLInputElement, value = input.checked): Promise<void> {
  if (state.updateInstalling || savingWindowState !== undefined) return
  savingWindowState = value
  input.disabled = true
  try {
    await saveConfig(undefined, { key: 'rememberWindowState', value }, async () => {
      // The row may have been rebuilt by search or a background refresh.
      const current = el<HTMLInputElement>('launcher-rememberWindowState') ?? input
      await setWindowPreference(current, value)
      views.refreshSettingsViewPreservingFocus()
    })
    flashSaved(t('Saved'))
  } catch {
    // The shared queue reports the error and leaves the committed value intact.
  } finally {
    savingWindowState = undefined
    const current = el<HTMLInputElement>('launcher-rememberWindowState')
    if (current) {
      current.checked = state.config.rememberWindowState ?? true
      current.disabled = false
      if (document.activeElement === document.body) current.focus({ preventScroll: true })
    }
  }
}

function shortcutMessage(result: CreateShortcutResult | RemoveShortcutResult): string {
  switch (result) {
    case 'created': return t('Shortcut "Moonshine" created on the desktop')
    case 'updated': return t('Shortcut "Moonshine" updated on the desktop')
    case 'removed': return t('Desktop shortcut removed')
    case 'absent': return t('No quick-play shortcut found')
  }
}

export async function editShortcut(action: string, flush: () => Promise<void>): Promise<void> {
  if (state.boot?.platform?.shortcut === false || editingShortcut || state.updateInstalling || (action !== 'create' && action !== 'remove')) return
  const revision = state.updateRevision
  const disable = (disabled: boolean) => {
    editingShortcut = disabled
    for (const btn of document.querySelectorAll<HTMLButtonElement>('[data-shortcut]')) btn.disabled = disabled
  }
  disable(true)
  el('shortcut-toast')?.remove()
  if (shortcutError && state.notice === shortcutError) setNotice()
  try {
    if (action === 'create') await flush()
    if (state.updateInstalling || revision !== state.updateRevision) return
    const result = await (action === 'create' ? createDesktopShortcut() : removeDesktopShortcut())
    const toast = document.createElement('div')
    toast.id = 'shortcut-toast'
    toast.setAttribute('role', 'status')
    document.body.append(toast)
    toast.textContent = shortcutMessage(result)
    window.setTimeout(() => toast.remove(), 3200)
  } catch (error) {
    setNotice(error, true)
    shortcutError = state.notice
    el('notice')?.scrollIntoView({ block: 'nearest' })
  } finally {
    disable(false)
    if (document.activeElement === document.body) el('shortcut-' + action)?.focus({ preventScroll: true })
  }
}
