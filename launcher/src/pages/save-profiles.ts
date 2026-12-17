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
// The Saves page shows a profile's saves only after it is opened there, once per session.
let opened = false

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

/** The Play page's picker: which playthrough the next start uses. Nothing is picked until the player picks. */
export function renderProfilePicker(): string {
  const list = profileList()
  if (!list) return ''
  const chosen = opened ? list.find(p => p.active) : undefined
  const disabled = profileBlocked() ? ' disabled' : ''
  return `<section class="quick-card profile-card${chosen ? '' : ' needs-pick'}" aria-labelledby="save-profile-label">
    <div class="section-head">
      <h2 class="section-title"><label id="save-profile-label" for="save-profile-select">${tx('Save profile')}</label></h2>
      <button type="button" class="link-btn" data-action="profiles-manage">${tx('Manage profiles')}</button>
    </div>
    <p class="runtime-detail">${tx('Pick which set of saves the game loads. Each profile is its own playthrough.')}</p>
    <select id="save-profile-select" class="profile-select"${disabled}>
      <option value=""${chosen ? '' : ' selected'} disabled>${tx('None selected')}</option>
      ${list.map(p => `<option value="${esc(p.id)}"${chosen?.id === p.id ? ' selected' : ''}>${esc(p.name)}</option>`).join('')}
      <option value="new-game">${tx('+ New game (new profile)')}</option>
    </select>
    ${chosen ? `<p class="runtime-detail">${profileDetail(chosen)}</p>`
      : `<p class="profile-pick-note" role="status">${tx('Pick a profile to play. Play stays locked until you do.')}</p>`}
  </section>`
}

/** Whether Play may start: a profile has been picked this session. */
export function profileChosen(): boolean {
  return opened
}

/** The open profile's name once one has been opened on the Saves page this session. */
export function openedProfile(): SaveProfile | undefined {
  return opened ? profileList()?.find(p => p.active) : undefined
}

/** Marks the active profile as the one the Saves page shows. */
export function markProfileOpened(): void {
  opened = true
}

function profileCard(p: SaveProfile, disabled: string): string {
  const isOpen = opened && p.active
  return `<article class="sv-profile${isOpen ? ' open' : ''}" aria-current="${isOpen ? 'true' : 'false'}">
      <div class="sv-profile-head">
        <h3 class="sv-profile-name"><bdi>${esc(p.name)}</bdi></h3>
        ${isOpen ? `<span class="runtime-tag ok">${tx('Open')}</span>` : p.active ? `<span class="runtime-tag">${tx('The game uses this')}</span>` : ''}
      </div>
      <p class="runtime-detail">${profileDetail(p)}</p>
      <div class="sv-profile-actions" role="group" aria-label="${esc(p.name)}">
        ${isOpen ? '' : `<button type="button" class="btn sm primary" data-action="profile-open" data-profile="${esc(p.id)}"${disabled}
          title="${p.active ? tx('Show the saves in this profile') : tx('Switch the game to this profile and show its saves')}">${tx('Open')}</button>`}
        <button type="button" class="btn sm" data-action="profile-rename" data-profile="${esc(p.id)}"${disabled}>${tx('Rename')}</button>
        ${p.active ? '' : `<button type="button" class="btn sm danger" data-action="profile-remove" data-profile="${esc(p.id)}"${disabled}>${tx('Delete profile')}</button>`}
      </div>
    </article>`
}

/** Step 1 of the Saves page: pick or make the profile whose saves are shown below. */
export function renderProfilesSection(noPrologue: boolean): string {
  const list = profileList()
  const disabled = profileBlocked() ? ' disabled' : ''
  const option = (action: string, title: string, text: string, off = '') => `<button type="button" class="sv-create-option"
      data-action="${action}"${disabled || off}><strong>${title}</strong><span>${text}</span></button>`
  return `<section class="sv-step" aria-labelledby="save-profiles-heading">
    <div class="sv-step-head">
      <span class="sv-step-n" aria-hidden="true">1</span>
      <div>
        <h2 class="card-title" id="save-profiles-heading" tabindex="-1">${tx('Choose a profile')}</h2>
        <p class="runtime-detail">${tx('A profile is its own set of saves, such as a story run or a save to mess around in. The game only sees the profile that is open. Open one to see and change its saves below.')}</p>
      </div>
    </div>
    ${list ? `<div class="sv-profiles">${list.map(p => profileCard(p, disabled)).join('')}</div>`
      : profileState?.error ? `<p class="runtime-files-note" role="alert">${esc(backendText(profileState.error))}</p>`
      : `<p class="save-empty">${tx('Loading saves…')}</p>`}
    ${list && list.length > 1 ? `<p class="runtime-detail sv-hint">${tx('To delete the profile the game uses, open another one first.')}</p>` : ''}
    <h3 class="sv-sub">${tx('Make a new profile')}</h3>
    <div class="sv-create">
      ${option('profile-new', tx('Empty profile'), tx('No saves yet. You can start it with a copy of the saves in the profile the game uses now.'))}
      ${option('point-new-game', tx('New game'), tx('An empty profile. Start the game and the story begins from the very start.'))}
      ${noPrologue
        ? option('point-skip-prologue', tx('New game without the prologue'), tx('A save at the start of Chapter 1, ready to load from the game menu.'))
        : option('point-skip-prologue', tx('New game without the prologue'), tx('Get the save key in step 2 first, then this makes a save at the start of Chapter 1.'), ' disabled')}
    </div>
  </section>`
}

/** `base`, or `base 2`, `base 3`… when a profile already has that name. */
function freeName(base: string): string {
  const taken = new Set((profileList() ?? []).map(p => p.name.toLowerCase()))
  if (!base || !taken.has(base.toLowerCase())) return base
  for (let n = 2; ; n++) {
    const name = `${base.slice(0, 36)} ${n}`
    if (!taken.has(name.toLowerCase())) return name
  }
}

export function askProfileName(heading: string, initial: string, action: string, offerCopy: boolean, renaming = false): Promise<{ name: string; copy: boolean } | null> {
  if (!renaming) initial = freeName(initial)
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

/** Makes an empty profile under a free version of `base`, switches the game to it and opens it. */
export async function newOpenedProfile(base: string): Promise<boolean> {
  const name = freeName(base.slice(0, 40))
  await changeProfiles(async dataDir => {
    const list = await createSaveProfile(dataDir, name, false)
    const id = list.find(p => p.name === name && !p.active)?.id
    return id ? switchSaveProfile(dataDir, id) : list
  }, () => t('Created {0} and opened it.', name))
  if (!profileList()?.find(p => p.name === name)?.active) return false
  opened = true
  redrawProfiles()
  return true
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
    if (!answer) return
    await changeProfiles(async dataDir => {
      const list = await createSaveProfile(dataDir, answer.name, answer.copy)
      const id = list.find(p => p.name === answer.name && !p.active)?.id
      return id ? switchSaveProfile(dataDir, id) : list
    }, () => t('Created {0} and opened it.', answer.name))
    opened = true
  } else if (name === 'profile-switch' && profile) {
    await switchProfile(profile.id)
  } else if (name === 'profile-open' && profile) {
    if (!profile.active) await switchProfile(profile.id)
    if (profileList()?.find(p => p.id === profile.id)?.active) {
      opened = true
      redrawProfiles()
      document.getElementById('saves-inside-heading')?.scrollIntoView({ block: 'start', behavior: 'smooth' })
    }
  } else if (name === 'profile-rename' && profile) {
    const answer = await askProfileName(t('Rename profile'), profile.name, t('Rename'), false, true)
    if (answer && answer.name !== profile.name) await changeProfiles(dataDir => renameSaveProfile(dataDir, profile.id, answer.name), () => t('Renamed to {0}.', answer.name))
  } else if (name === 'profile-remove' && profile && !profile.active) {
    if (!await confirmAction(t('Delete the profile {0}?', profile.name),
      `<p>${tx('The profile and its saves leave the list. A backup of its saves is kept: you can bring them back from Backups, into whichever profile is open.')}</p>`,
      t('Delete profile'), t('Cancel'), true)) return
    await changeProfiles(dataDir => removeSaveProfile(dataDir, profile.id), () => t('Deleted {0}. Its saves are kept under Backups.', profile.name))
  }
}

document.addEventListener('change', event => {
  const select = event.target
  if (!(select instanceof HTMLSelectElement) || select.id !== 'save-profile-select') return
  if (select.value === 'new-game') {
    void import('./story-points').then(m => m.runStoryPointAction('point-new-game', select)).finally(redrawProfiles)
    return
  }
  const id = select.value
  void (async () => {
    if (!profileList()?.find(p => p.id === id)?.active) await switchProfile(id)
    if (profileList()?.find(p => p.id === id)?.active) opened = true
    redrawProfiles()
    void import('../shell').then(m => m.updateChrome())
  })()
})
