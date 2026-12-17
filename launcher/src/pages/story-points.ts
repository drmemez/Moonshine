import { listStoryPoints, removeStoryPoint, startProfileFromPoint, type StoryPoint } from '../api/save-editor'
import { backendText } from '../backend-text'
import { confirmAction } from '../confirm'
import { setNotice } from '../feedback'
import { getLanguage, t } from '../i18n'
import { isBusyProcess, tx } from '../render'
import { state } from '../state'
import { esc } from '../ui'
import { views } from '../views'
import { askProfileName, refreshSaveProfiles } from './save-profiles'
import { saveDate } from './saves/confirm'

let pointState: { dataDir: string; list?: StoryPoint[]; error?: string; showAll?: boolean } | undefined
let pointRequest = 0
let pointBusy = false

function pointBlocked(): boolean {
  return pointBusy || !!state.setupBusy || state.updateInstalling || state.runtimeBusy || isBusyProcess()
}

function pointTitle(point: StoryPoint): string {
  return point.title.replace(/^\(Autosave\)\s*/, '')
}

function pointPercent(point: StoryPoint): string {
  return point.percent == null ? '—' : t('{0}%', point.percent.toLocaleString(getLanguage(), { maximumFractionDigits: 2 }))
}

/** The earliest point past the opening mission, for a playthrough that skips it. */
function afterPrologue(list: StoryPoint[]): StoryPoint | undefined {
  return list.find(p => (p.percent ?? 0) > 0 && !/prologue/i.test(pointTitle(p)))
}

export async function refreshStoryPoints(): Promise<void> {
  const dataDir = state.config.paths.dataDir
  if (!dataDir) return
  const mine = ++pointRequest
  try {
    const list = await listStoryPoints(dataDir)
    if (mine === pointRequest) pointState = { dataDir, list, showAll: pointState?.dataDir === dataDir && pointState.showAll }
  } catch (error) {
    if (mine === pointRequest) pointState = { dataDir, error: String(error) }
  }
  if (state.tab === 'Saves') views.renderPane()
}

function pointRow(point: StoryPoint, disabled: string): string {
  const pct = Math.max(0, Math.min(100, point.percent ?? 0))
  return `<li class="sp-point">
    <span class="sp-mark" style="--at:${pct}%"></span>
    <div class="sp-info">
      <strong><bdi>${esc(pointTitle(point))}</bdi></strong>
      <small>${esc(pointPercent(point))} · ${esc(saveDate(point.savedAt))}</small>
    </div>
    <div class="runtime-actions">
      <button type="button" class="btn sm" data-action="point-start" data-point="${esc(point.id)}"${disabled}>${tx('New profile from here')}</button>
      <button type="button" class="btn sm ghost" data-action="point-remove" data-point="${esc(point.id)}" aria-label="${esc(t('Forget {0}', pointTitle(point)))}"${disabled}>${tx('Forget')}</button>
    </div>
  </li>`
}

export function renderStoryPointsSection(): string {
  const dataDir = state.config.paths.dataDir
  const ours = pointState?.dataDir === dataDir ? pointState : undefined
  const disabled = pointBlocked() ? ' disabled' : ''
  const list = ours?.list ?? []
  const shown = ours?.showAll ? list : list.slice(-8)
  const skip = afterPrologue(list)
  return `<section aria-labelledby="story-points-heading" class="sp-section">
    <div class="card-head">
      <h2 class="card-title" id="story-points-heading">${tx('Story timeline')}</h2>
      <div class="runtime-actions">
        <button type="button" class="btn sm" data-action="point-new-game"${disabled}>${tx('New game')}</button>
        ${skip ? `<button type="button" class="btn sm primary" data-action="point-start" data-point="${esc(skip.id)}"${disabled}>${tx('Skip the prologue')}</button>` : ''}
      </div>
    </div>
    <p class="runtime-detail">${tx('Moonshine keeps a copy of every story save it sees, from your saves, other profiles and backups. Start a new profile from any of them to replay from that point; your other profiles are not touched.')}</p>
    ${ours?.error ? `<p class="runtime-files-note" role="alert">${esc(backendText(ours.error))}</p>`
      : !ours ? `<p class="save-empty">${tx('Looking for story saves…')}</p>`
      : !list.length ? `<p class="save-empty">${tx('No story points yet. They appear once the game has saved.')}</p>`
      : `<ol class="sp-list">${shown.map(p => pointRow(p, disabled)).join('')}</ol>
        ${list.length > shown.length ? `<button type="button" class="link-btn" data-action="point-show-all">${tx('Show all {0} points', list.length)}</button>` : ''}`}
    ${skip ? '' : list.length ? `<p class="runtime-detail">${tx('Skip the prologue appears once there is a save from after the opening mission.')}</p>` : ''}
  </section>`
}

async function changePoints<T>(work: (dataDir: string) => Promise<T>): Promise<T | undefined> {
  const dataDir = state.config.paths.dataDir
  if (!dataDir || pointBlocked()) return
  pointBusy = true
  views.renderPane()
  try {
    return await work(dataDir)
  } catch (error) {
    setNotice(error, true)
  } finally {
    pointBusy = false
    if (state.tab === 'Saves') views.renderPane()
  }
}

export async function runStoryPointAction(name: string, trigger?: HTMLElement): Promise<void> {
  const id = trigger?.dataset.point ?? ''
  const point = pointState?.list?.find(p => p.id === id)
  if (name === 'point-show-all') {
    if (pointState) pointState.showAll = true
    views.renderPane()
  } else if (name === 'point-new-game') {
    const answer = await askProfileName(t('New game'), t('New game'), t('Create'), false)
    if (!answer) return
    await changePoints(async dataDir => {
      const { createSaveProfile } = await import('../api/saves')
      await createSaveProfile(dataDir, answer.name, false)
      setNotice(t('{0} is ready. Switch to it under Save profiles, then start the game for a fresh story.', answer.name))
      await refreshSaveProfiles()
    })
  } else if (name === 'point-start' && point) {
    const answer = await askProfileName(t('New profile from {0}', pointTitle(point)), pointTitle(point), t('Create'), false)
    if (!answer) return
    await changePoints(async dataDir => {
      await startProfileFromPoint(dataDir, point.id, answer.name)
      setNotice(t('{0} is ready. Switch to it under Save profiles, then load the save from the game menu.', answer.name))
      await refreshSaveProfiles()
    })
  } else if (name === 'point-remove' && point) {
    if (!await confirmAction(t('Forget {0}?', pointTitle(point)), `<p>${tx('Only this copy is removed. Your saves and profiles stay as they are.')}</p>`, t('Forget'))) return
    const list = await changePoints(dataDir => removeStoryPoint(dataDir, point.id))
    if (list && pointState) pointState.list = list
    views.renderPane()
  }
}
