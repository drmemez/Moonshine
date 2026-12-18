import {
  backupSaves, currentSaves, deleteSaveBackups, findSaves, importSaves, listSaveBackups,
  openSavesFolder, previewSaveImport, restoreSaves, type ImportResult, type SaveBackup,
} from '../api/saves'
import { reportInGame } from '../api/save-editor'
import { backendText } from '../backend-text'
import { confirmAction } from '../confirm'
import { icons } from '../controls'
import { setNotice } from '../feedback'
import { t } from '../i18n'
import { el, isBusyProcess, tx } from '../render'
import { state } from '../state'
import type { SaveSource } from '../types'
import { esc } from '../ui'
import { type Page, views } from '../views'
import { open } from '@tauri-apps/plugin-dialog'
import { confirmSaveImport, confirmSaveRestore, containerName, saveDate, slotCount } from './saves/confirm'
import { newOpenedProfile, openedProfile, renderProfilesSection } from './save-profiles'
import { group } from './saves/group'
import { refreshStorySaves, renderSaveEditor, renderStorySavesSection, storySavesOpen } from './save-editor'
import { noPrologueAvailable, refreshStoryPoints, renderStoryPointsSection } from './story-points'
import './saves.css'

export { confirmSaveImport } from './saves/confirm'

function redrawSaves(): void {
  if (state.tab === 'Saves') views.renderPane()
}

function clearSaveSourcesNotice(): void {
  if (state.saveSourcesNotice && state.notice === state.saveSourcesNotice) setNotice()
  state.saveSourcesNotice = undefined
}

// Each section settles independently. A slow discovery must not block recovery.
async function refreshSaveSources(): Promise<void> {
  const request = ++state.saveSourcesRequest
  const dataDir = state.config.paths.dataDir
  if (!dataDir) return
  const active = () => request === state.saveSourcesRequest && dataDir === state.config.paths.dataDir
  const extra = state.savesExtra
  const overview: NonNullable<typeof state.saveOverview> = { dataDir }
  const reads: Promise<void>[] = []
  if (state.tab === 'Saves') {
    state.saveOverview = overview
    void refreshStorySaves()
    void refreshStoryPoints()
    reads.push(
      currentSaves(dataDir).then(value => { overview.current = value }, error => { overview.currentError = String(error) }),
      listSaveBackups(dataDir).then(value => { overview.backups = value }, error => { overview.backupsError = String(error) }),
    )
    for (const read of reads) void read.then(() => { if (active()) redrawSaves() })
  }
  state.saveSources = null
  redrawSaves()
  try {
    const sources = await findSaves(dataDir, extra)
    if (!active()) return
    // The backend also checks filesystem identity, including aliases and nested paths.
    const others = sources.filter(src => src.dataDir !== dataDir)
    state.saveSources = others
    if (extra && !others.some(src => src.chosen)) {
      setNotice(t('No saves found in that folder. Choose another install or a backup folder.'), true)
      state.saveSourcesNotice = state.notice
    } else {
      clearSaveSourcesNotice()
    }
  } catch (error) {
    if (!active()) return
    state.saveSources = []
    overview.sourcesError = String(error)
    if (state.tab === 'Saves') {
      clearSaveSourcesNotice()
    } else {
      setNotice(error, true)
      state.saveSourcesNotice = state.notice
    }
  }
  redrawSaves()
  await Promise.all(reads)
}

function saveError(message: string): string {
  return `<div class="runtime-actions save-error"><p class="runtime-files-note" role="alert">${esc(backendText(message))}</p>
    <button type="button" class="btn sm" data-action="saves-refresh">${tx('Try again')}</button></div>`
}

function saveReason(reason: string): string {
  if (reason === 'Manual backup') return t('Manual backup')
  if (reason === 'Before restore') return t('Before restore')
  if (reason === 'Before playing') return t('Before playing')
  if (reason === 'Before a story move') return t('Before a story move')
  if (reason === 'Before import') return t('Before import')
  const from = /^Before import from (.+)$/.exec(reason)
  if (from) return t('Before import from {0}', from[1])
  const removed = /^Removed profile (.+)$/.exec(reason)
  if (removed) return t('Removed profile {0}', removed[1])
  const edit = /^Before editing (.+)$/.exec(reason)
  if (edit) return t('Before editing {0}', containerName(edit[1]))
  const deleted = /^Before deleting (.+)$/.exec(reason)
  if (deleted) return t('Before deleting {0}', containerName(deleted[1]))
  const version = /^Before update to (.+)$/.exec(reason)
  return version ? t('Before update to {0}', version[1]) : reason
}

function backupRow(backup: SaveBackup, destination: string, disabled: string): string {
  const date = saveDate(backup.created)
  const attrs = `data-backup="${esc(backup.id)}" data-destination="${esc(destination)}"`
  return `<article class="runtime-row" data-backup-row="${esc(backup.id)}">
    <div class="runtime-info">
      <h3 class="runtime-title">${esc(date)}</h3>
      <p class="runtime-detail">${esc(slotCount(backup.slots))} · ${esc(saveReason(backup.reason))}</p>
    </div>
    <div class="runtime-actions" role="group" aria-label="${esc(date)}">
      <button type="button" class="btn sm" data-action="saves-restore" ${attrs}${disabled}>${tx('Restore backup')}</button>
      <button type="button" class="btn sm icon-only ghost" data-action="saves-open" ${attrs} title="${tx('Open folder')}" aria-label="${tx('Open folder')}">${icons.folder}</button>
      <button type="button" class="btn sm danger" data-action="saves-backup-delete" ${attrs}${disabled}>${tx('Delete backup')}</button>
    </div>
  </article>`
}

function saveChangesBlocked(): boolean {
  return !!state.setupBusy || state.updateInstalling || state.runtimeBusy || isBusyProcess()
}

function renderSaves(): string {
  const dataDir = state.config.paths.dataDir
  if (!dataDir) return `<button type="button" class="btn sm" data-jump-settings="folders" data-focus-path="dataDir">${tx('Choose data folder')}</button>`
  const overview = state.saveOverview?.dataDir === dataDir ? state.saveOverview : undefined
  if (overview?.currentError && overview.currentError === overview.sourcesError && overview.currentError === overview.backupsError) {
    return `<section class="card save-current" id="saves-heading" tabindex="-1">
      <bdi dir="ltr" class="runtime-detail save-path">${esc(dataDir)}</bdi>
      ${saveError(overview.currentError)}
      <button type="button" class="btn sm" data-jump-settings="folders" data-focus-path="dataDir">${tx('Choose data folder')}</button>
    </section>`
  }
  const current = overview?.current
  const backups = overview?.backups
  const undo = state.saveUndo?.dataDir === dataDir ? state.saveUndo.backupId : null
  const disabled = saveChangesBlocked() ? ' disabled' : ''
  const destination = `data-destination="${esc(dataDir)}"`
  const sources = (state.saveSources ?? []).filter(src => src.dataDir !== dataDir)
  const profile = openedProfile()
  const profileOpen = !!profile
  const rows = sources.map((src, index) => {
    const older = !!(current?.newest && src.newest && src.newest < current.newest)
    const result = state.setupResults['saves:' + JSON.stringify([dataDir, src.dataDir])]
    return `<article class="runtime-row">
      <div class="runtime-info">
        <div class="runtime-title-line">
          <span class="dot ${older ? 'warn' : 'hollow'}"></span>
          <h3 class="runtime-title">${tx(src.label)}</h3>
          <span class="runtime-tag">${esc(slotCount(src.slots))}</span>
        </div>
        <bdi dir="ltr" class="runtime-detail save-path">${esc(src.dataDir)}</bdi>
        <p class="runtime-detail">${tx('Newest save {0}', saveDate(src.newest))}${older ? ` · <span class="save-warning">${tx('Older than your current saves')}</span>` : ''}</p>
        ${result ? `<p class="runtime-files-note">${esc(backendText(result))}</p>` : ''}
      </div>
      <div class="runtime-actions" role="group" aria-label="${esc(src.dataDir)}">
        <button type="button" class="btn sm primary" id="save-source-${index}" data-action="saves-import" data-source="${esc(src.dataDir)}" ${destination}${disabled}>
          ${icons.download}<span>${profileOpen ? tx('Import…') : tx('Import as a new profile…')}</span>
        </button>
      </div>
    </article>`
  }).join('')
  const busy = state.setupBusy === 'saves-preview' ? tx('Checking…')
    : state.setupBusy === 'saves-import' ? tx('Importing saves…')
    : state.setupBusy === 'saves-backup' ? tx('Backing up saves…')
    : state.setupBusy === 'saves-restore' ? tx('Restoring saves…') : ''
  const importBody = `
        <div class="sv-group-tools">
          <p class="runtime-detail">${profileOpen
            ? tx('Copies the saves from another install into {0}. Slots with the same number are replaced; your saves are backed up first.', profile.name)
            : tx('Brings the saves from another install in as a new profile, so nothing you have now changes.')}</p>
          <button type="button" class="btn sm" id="saves-browse" data-action="saves-browse"${state.setupBusy ? ' disabled' : ''}>${icons.folder}<span>${tx('Pick folder')}</span></button>
        </div>
        ${rows || (overview?.sourcesError ? saveError(overview.sourcesError)
          : `<p class="save-empty">${state.saveSources === null ? tx('Looking for saves…') : tx('No other saves found. Pick a folder to search another location.')}</p>`)}`
  return `
    <p class="runtime-detail sv-intro">${tx('Saves live inside profiles. First choose or make a profile, then edit, copy, move through the story or delete the saves inside it. Every change backs up your saves first.')}</p>
    <div class="sv-import">${group('import', tx('Import saves'), tx('From another install, a backup folder or a save pack.'), importBody,
      { headingId: 'save-source-heading', tag: sources.length ? String(sources.length) : undefined })}</div>
    ${renderProfilesSection(noPrologueAvailable())}
    <section class="sv-step" aria-labelledby="saves-inside-heading">
      <div class="sv-step-head">
        <span class="sv-step-n" aria-hidden="true">2</span>
        <div>
          <h2 class="card-title" id="saves-inside-heading" tabindex="-1">${profile ? tx('Saves in {0}', profile.name) : tx('Saves in the profile')}</h2>
          <p class="runtime-detail">${profile ? tx('These are the saves the game loads while this profile is open.') : tx('Open a profile in step 1 to see its saves here.')}</p>
        </div>
      </div>
      ${profile ? `
      <div class="sv-toolbar">
        <div class="runtime-info">
          ${overview?.currentError ? saveError(overview.currentError) : `<p class="runtime-detail">${!current ? tx('Loading saves…')
            : current.slots ? `${esc(slotCount(current.slots))} · ${tx('Newest save {0}', saveDate(current.newest))}` : tx('No story saves yet.')}</p>`}
          <bdi dir="ltr" class="runtime-detail save-path" id="saves-heading" tabindex="-1">${esc(current?.path || dataDir)}</bdi>
        </div>
        <div class="runtime-actions">
          <button type="button" class="btn sm" data-action="saves-open" ${destination} title="${tx('Show this profile’s save files in Explorer')}">${icons.folder}<span>${tx('Open folder')}</span></button>
          <button type="button" class="btn sm" id="saves-backup" data-action="saves-backup" ${destination}${current?.slots ? disabled : ' disabled'}
            title="${tx('Keep a copy of every save in this profile under Backups')}">${tx('Back up now')}</button>
        </div>
      </div>
      ${busy ? `<p class="runtime-detail" role="status">${busy}</p>` : ''}
      ${undo ? `<div class="runtime-actions save-undo" role="status">
        <span class="runtime-detail">${tx('Previous saves backed up as {0}', undo)}</span>
        ${backups?.some(b => b.id === undo) ? `<button type="button" class="btn sm" data-action="saves-restore" data-backup="${esc(undo)}" ${destination}${disabled}>${tx('Restore backup')}</button>` : ''}
      </div>` : ''}
      ${renderStorySavesSection()}
      ${renderStoryPointsSection()}
      ${group('backups', tx('Backups'), tx('Restore or delete the copies made before each change.'), `
        <div class="sv-group-tools">
          <p class="runtime-detail">${tx('Moonshine makes one before every change, and Back up now makes one any time. Restore puts a backup’s saves into the open profile, replacing what is there; those are backed up first too. Delete backup removes a backup for good.')}</p>
          ${backups?.length ? `<button type="button" class="btn sm danger" data-action="saves-backups-clear" ${destination}${disabled}>${tx('Delete all backups')}</button>` : ''}
        </div>
        ${backups?.length ? backups.map(b => backupRow(b, dataDir, disabled)).join('')
          : overview?.backupsError ? saveError(overview.backupsError)
          : `<p class="save-empty">${backups ? tx('No backups yet.') : tx('Loading backups…')}</p>`}`,
        { headingId: 'save-backups-heading', closed: true, tag: backups?.length ? String(backups.length) : undefined })}` : `<div class="sv-closed"><p>${tx('Open a profile in step 1 to see its saves here.')}</p></div>`}
    </section>`
}

const savesPage: Page = {
  render: () => storySavesOpen()
    ? `<div class="runtimes-stack saves-page">${renderSaveEditor()}</div>`
    : `<div class="runtimes-stack saves-page">${renderSaves()}</div>`,
  restoreFocus: true,
  mounted() {
    if (document.activeElement?.id === 'saves-heading') document.activeElement.scrollIntoView({ block: 'start' })
  },
  update() {
    for (const button of document.querySelectorAll<HTMLButtonElement>('.saves-page [data-action="saves-import"], .saves-page [data-action="saves-restore"]')) {
      button.disabled = saveChangesBlocked()
    }
    const backup = el<HTMLButtonElement>('saves-backup')
    if (backup) backup.disabled = saveChangesBlocked() || !state.saveOverview?.current?.slots
  },
}

async function changeSaves<T>(action: string, work: () => Promise<T>): Promise<T> {
  const focus = state.tab === 'Saves' ? document.activeElement?.id : undefined
  state.setupBusy = action
  views.renderPane()
  try {
    return await work()
  } finally {
    state.setupBusy = null
    if (state.tab === 'Saves' || state.tab === 'System' || state.tab === 'Play') views.renderPane()
    else views.updateChrome()
    if (focus && state.tab === 'Saves' && document.activeElement === document.body) el(focus)?.focus({ preventScroll: true })
  }
}

function rememberBackup(dataDir: string, backupId: string | null): void {
  if (dataDir !== state.config.paths.dataDir) return
  state.saveUndo = backupId ? { dataDir, backupId } : undefined
  void refreshSaveSources()
}

// Also used by first run. Never commit a preview after a path change or a cancelled dialog.
async function importSaveSource(src: SaveSource): Promise<ImportResult | null> {
  const dataDir = state.config.paths.dataDir
  const tab = state.tab
  if (!dataDir || src.dataDir === dataDir || saveChangesBlocked()) return null
  const key = 'saves:' + JSON.stringify([dataDir, src.dataDir])
  const active = () => state.config.paths.dataDir === dataDir && state.tab === tab
  try {
    return await changeSaves('saves-preview', async () => {
      const preview = await previewSaveImport(dataDir, src.dataDir)
      if (!active() || !await confirmSaveImport(preview)) return null
      if (!active() || isBusyProcess() || state.updateInstalling || state.runtimeBusy) return null
      state.setupBusy = 'saves-import'
      // Update the existing live region after the confirmation dialog closes.
      const status = el('setup-import-status')
      if (status) status.textContent = t('Importing saves…')
      redrawSaves()
      const result = await importSaves(preview, src.label)
      state.setupResults[key] = result.message
      setNotice()
      rememberBackup(dataDir, result.backupId)
      return result
    })
  } catch (error) {
    state.setupResults[key] = String(error)
    if (active()) {
      setNotice(error, true)
      redrawSaves()
    }
    return null
  }
}

async function runSaveAction(name: string, triggerBtn?: HTMLButtonElement): Promise<void> {
  const dataDir = state.config.paths.dataDir
  if (!dataDir || state.updateInstalling) return
  const { destination, source, backup } = triggerBtn?.dataset ?? {}
  if (state.setupBusy && name !== 'saves-open') return
  try {
    if (name === 'saves-refresh') return await refreshSaveSources()
    if (name === 'saves-browse') {
      const chosen = await open({ title: t('Select a save folder'), directory: true, multiple: false, defaultPath: state.savesExtra || dataDir || state.boot?.platform?.dataDir })
      if (typeof chosen === 'string' && dataDir === state.config.paths.dataDir && !state.setupBusy) {
        state.savesExtra = chosen
        await refreshSaveSources()
      }
      return
    }
    if (destination !== dataDir) return
    const snapshot = state.saveOverview
    const entry = snapshot?.dataDir === dataDir ? snapshot.backups?.find(b => b.id === backup) : undefined
    if (backup && !entry) return
    if (name === 'saves-open') return await openSavesFolder(dataDir, backup ?? null)
    if (saveChangesBlocked()) return
    if (name === 'saves-import') {
      const src = state.saveSources?.find(s => s.dataDir === source)
      if (!src) return
      if (!openedProfile() && !await newOpenedProfile(t('Imported from {0}', src.label))) return
      await importSaveSource(src)
    } else if (name === 'saves-backup') {
      await changeSaves(name, async () => {
        await backupSaves(dataDir)
        if (dataDir !== state.config.paths.dataDir) return
        setNotice(t('Saves backed up.'))
        void refreshSaveSources()
      })
    } else if (name === 'saves-backup-delete' && entry) {
      if (!await confirmAction(t('Delete this backup?'), `<p>${esc(saveDate(entry.created))} · ${esc(saveReason(entry.reason))}</p>
        <p>${tx('This backup is removed for good and cannot be restored afterwards. Your saves stay as they are.')}</p>`, t('Delete backup'), t('Cancel'), true)) return
      if (saveChangesBlocked() || dataDir !== state.config.paths.dataDir) return
      await changeSaves(name, async () => {
        await deleteSaveBackups(dataDir, [entry.id])
        if (state.saveUndo?.backupId === entry.id) state.saveUndo = undefined
        setNotice(t('Backup deleted.'))
        void refreshSaveSources()
      })
    } else if (name === 'saves-backups-clear') {
      const all = snapshot?.dataDir === dataDir ? snapshot.backups ?? [] : []
      if (!all.length) return
      if (!await confirmAction(t('Delete all {0} backups?', all.length),
        `<p>${tx('Every backup is removed for good and none can be restored afterwards. Your saves and profiles stay as they are.')}</p>`,
        t('Delete all backups'), t('Cancel'), true)) return
      if (saveChangesBlocked() || dataDir !== state.config.paths.dataDir) return
      await changeSaves(name, async () => {
        await deleteSaveBackups(dataDir, all.map(b => b.id))
        state.saveUndo = undefined
        setNotice(t('All backups deleted.'))
        void refreshSaveSources()
      })
    } else if (name === 'saves-restore' && entry) {
      if (!await confirmSaveRestore(entry) || saveChangesBlocked() || dataDir !== state.config.paths.dataDir) return
      await changeSaves(name, async () => {
        void reportInGame(state.config, 'working', t('Restoring a backup'), t('Putting your saves back'))
        const undo = await restoreSaves(dataDir, entry.id).catch(error => {
          void reportInGame(state.config, 'failed', t('Restoring a backup'), String(error))
          throw error
        })
        void reportInGame(state.config, 'done', t('Saves restored.'), t('Load the restored save from the pause menu.'))
        if (dataDir !== state.config.paths.dataDir) return
        for (const src of state.saveSources ?? []) delete state.setupResults['saves:' + JSON.stringify([dataDir, src.dataDir])]
        setNotice(t('Saves restored.'))
        rememberBackup(dataDir, undo)
      })
    }
  } catch (error) {
    if (dataDir === state.config.paths.dataDir) setNotice(error, true)
  }
}

export { importSaveSource, refreshSaveSources, runSaveAction, savesPage }
