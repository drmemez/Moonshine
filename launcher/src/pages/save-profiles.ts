import {
  createSaveProfile, listSaveProfiles, removeSaveProfile, renameSaveProfile, switchSaveProfile,
  type SaveProfile,
} from '../api/saves'
import { backendText } from '../backend-text'
import { confirmAction } from '../confirm'
import { setNotice } from '../feedback'
import { t } from '../i18n'
import { isBusyProcess, tx } from '../render'
import { state } from '../state'
import { esc } from '../ui'
import { views } from '../views'
import { saveDate, slotCount } from './saves/confirm'

let profileState: { dataDir: string; list?: SaveProfile[]; error?: string } | undefined
let profileRequest = 0
let profileBusy = false

function profileList(): SaveProfile[] | undefined {
  return profileState?.dataDir === state.config.paths.dataDir ? profileState.list : undefined
}

function profileBlocked(): boolean {
  return profileBusy || !!state.setupBusy || state.updateInstalling || state.runtimeBusy || isBusyProcess()
}

function redrawProfiles(): void {
  if (state.tab === 'Play' || state.tab === 'Saves') views.renderPane()
}

export async function refreshSaveProfiles(): Promise<void> {
  const dataDir = state.config.paths.dataDir
  if (!dataDir) return
  const mine = ++profileRequest
  try {
    const list = await listSaveProfiles(dataDir)
    if (mine === profileRequest) profileState = { dataDir, list }
  } catch (error) {
    if (mine === profileRequest) profileState = { dataDir, error: String(error) }
  }
  redrawProfiles()
}

function profileDetail(profile: SaveProfile): string {
  if (!profile.slots) return tx('No story saves yet.')
  const parts = [esc(slotCount(profile.slots)), tx('Newest save {0}', saveDate(profile.newest))]
  if (profile.label) parts.push(`<bdi>${esc(profile.label)}</bdi>`)
  return parts.join(' · ')
}

/** The Play page's picker: which playthrough the next start uses. */
export function renderProfilePicker(): string {
  const list = profileList()
  if (!list || list.length < 2) {
    return list ? `<section class="quick-card profile-card" aria-label="${tx('Save profile')}">
      <div class="section-head">
        <h2 class="section-title">${tx('Save profile')}</h2>
        <button type="button" class="link-btn" data-action="profile-new">${tx('New profile')}</button>
      </div>
      <p class="runtime-detail">${tx('Keep separate playthroughs, such as a story run and a free-roam save, and pick one before you play.')}</p>
    </section>` : ''
  }
  const active = list.find(p => p.active)
  const disabled = profileBlocked() ? ' disabled' : ''
  return `<section class="quick-card profile-card" aria-label="${tx('Save profile')}">
    <div class="section-head">
      <h2 class="section-title"><label for="save-profile-select">${tx('Save profile')}</label></h2>
      <button type="button" class="link-btn" data-action="profiles-manage">${tx('Manage')}</button>
    </div>
    <select id="save-profile-select" class="profile-select"${disabled}>
      ${list.map(p => `<option value="${esc(p.id)}"${p.active ? ' selected' : ''}>${esc(p.name)}</option>`).join('')}
    </select>
    ${active ? `<p class="runtime-detail">${profileDetail(active)}</p>` : ''}
  </section>`
}

/** The Saves page's list of profiles. */
export function renderProfilesSection(): string {
  const list = profileList()
  const disabled = profileBlocked() ? ' disabled' : ''
  const rows = (list ?? []).map(p => `<article class="runtime-row">
      <div class="runtime-info">
        <div class="runtime-title-line">
          <span class="dot ${p.active ? 'ok' : 'hollow'}"></span>
          <h3 class="runtime-title">${esc(p.name)}</h3>
          ${p.active ? `<span class="runtime-tag">${tx('Active')}</span>` : ''}
        </div>
        <p class="runtime-detail">${profileDetail(p)}</p>
      </div>
      <div class="runtime-actions" role="group" aria-label="${esc(p.name)}">
        ${p.active ? '' : `<button type="button" class="btn sm primary" data-action="profile-switch" data-profile="${esc(p.id)}"${disabled}>${tx('Switch to this')}</button>`}
        <button type="button" class="btn sm" data-action="profile-rename" data-profile="${esc(p.id)}"${disabled}>${tx('Rename')}</button>
        ${p.active ? '' : `<button type="button" class="btn sm ghost" data-action="profile-remove" data-profile="${esc(p.id)}"${disabled}>${tx('Remove')}</button>`}
      </div>
    </article>`).join('')
  return `<section aria-labelledby="save-profiles-heading">
    <div class="card-head">
      <h2 class="card-title" id="save-profiles-heading" tabindex="-1">${tx('Save profiles')}</h2>
      <button type="button" class="btn sm" data-action="profile-new"${disabled}>${tx('New profile')}</button>
    </div>
    <p class="runtime-detail">${tx('Keep separate playthroughs, such as a story run and a free-roam save, and pick one before you play.')}</p>
    ${rows || (profileState?.error ? `<p class="runtime-files-note" role="alert">${esc(backendText(profileState.error))}</p>`
      : `<p class="save-empty">${tx('Loading saves…')}</p>`)}
  </section>`
}

export function askProfileName(heading: string, initial: string, action: string, offerCopy: boolean): Promise<{ name: string; copy: boolean } | null> {
  const dialog = document.createElement('dialog')
  dialog.className = 'save-confirm'
  dialog.setAttribute('aria-labelledby', 'profile-heading')
  dialog.innerHTML = `
    <h2 id="profile-heading">${esc(heading)}</h2>
    <form method="dialog" class="profile-form">
      <label for="profile-name">${tx('Profile name')}</label>
      <input id="profile-name" type="text" maxlength="40" required value="${esc(initial)}" autocomplete="off">
      ${offerCopy ? `<label class="profile-copy"><input id="profile-copy" type="checkbox"> ${tx('Start with a copy of the current saves')}</label>` : ''}
      <div class="version-actions">
        <button class="btn sm" value="cancel" formnovalidate>${tx('Cancel')}</button>
        <button class="btn sm primary" value="confirm">${esc(action)}</button>
      </div>
    </form>`
  document.body.append(dialog)
  const input = dialog.querySelector<HTMLInputElement>('#profile-name')!
  return new Promise(resolve => {
    dialog.addEventListener('close', () => {
      const name = input.value.trim()
      const copy = !!dialog.querySelector<HTMLInputElement>('#profile-copy')?.checked
      dialog.remove()
      resolve(dialog.returnValue === 'confirm' && name ? { name, copy } : null)
    }, { once: true })
    dialog.showModal()
    input.select()
  })
}

async function changeProfiles(work: (dataDir: string) => Promise<SaveProfile[]>, done?: (list: SaveProfile[]) => string): Promise<void> {
  const dataDir = state.config.paths.dataDir
  if (!dataDir || profileBlocked()) return
  profileBusy = true
  redrawProfiles()
  try {
    const list = await work(dataDir)
    if (dataDir !== state.config.paths.dataDir) return
    profileState = { dataDir, list }
    if (done) setNotice(done(list))
    // The active saves may have changed under the Saves page.
    state.saveOverview = undefined
    if (state.tab === 'Saves') void import('./saves').then(m => m.refreshSaveSources())
  } catch (error) {
    if (dataDir === state.config.paths.dataDir) setNotice(error, true)
  } finally {
    profileBusy = false
    redrawProfiles()
  }
}

async function switchProfile(id: string): Promise<void> {
  const name = profileList()?.find(p => p.id === id)?.name
  if (!name) return
  await changeProfiles(dataDir => switchSaveProfile(dataDir, id), () => t('Switched to {0}.', name))
}

export async function runProfileAction(name: string, trigger?: HTMLElement): Promise<void> {
  const id = trigger?.dataset.profile ?? ''
  const profile = profileList()?.find(p => p.id === id)
  if (profileBlocked()) return
  if (name === 'profile-new') {
    const answer = await askProfileName(t('New profile'), '', t('Create'), true)
    if (answer) await changeProfiles(dataDir => createSaveProfile(dataDir, answer.name, answer.copy))
  } else if (name === 'profile-switch' && profile) {
    await switchProfile(profile.id)
  } else if (name === 'profile-rename' && profile) {
    const answer = await askProfileName(t('Rename profile'), profile.name, t('Rename'), false)
    if (answer && answer.name !== profile.name) await changeProfiles(dataDir => renameSaveProfile(dataDir, profile.id, answer.name))
  } else if (name === 'profile-remove' && profile && !profile.active) {
    if (!await confirmAction(t('Remove {0}?', profile.name),
      `<p>${tx('Its saves are kept as a backup you can restore from Backups.')}</p>`, t('Remove'))) return
    await changeProfiles(dataDir => removeSaveProfile(dataDir, profile.id))
  }
}

document.addEventListener('change', event => {
  const select = event.target
  if (select instanceof HTMLSelectElement && select.id === 'save-profile-select') {
    void switchProfile(select.value)
  }
})
