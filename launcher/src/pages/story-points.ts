import { open } from '@tauri-apps/plugin-dialog'
import { importStoryPoints, listStoryPoints, removeStoryPoint, startProfileFromPoint, type StoryMission, type StoryPoint, type StoryTimeline } from '../api/save-editor'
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

let pointState: { dataDir: string; line?: StoryTimeline; error?: string; showAll?: boolean; chapter?: number } | undefined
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

function points(): StoryPoint[] {
  return pointState?.line?.points ?? []
}

/** The earliest save sitting just before `mission`: the start of it. */
function pointBefore(mission: string): StoryPoint | undefined {
  return points().filter(p => p.upNext === mission).sort((a, b) => (a.percent ?? 0) - (b.percent ?? 0))[0]
}

/** The earliest save with the opening mission done, for a playthrough that skips it. */
function afterPrologue(): StoryPoint | undefined {
  const known = points().filter(p => p.done?.includes('int_prolo')).sort((a, b) => (a.percent ?? 0) - (b.percent ?? 0))[0]
  return known ?? points().find(p => (p.percent ?? 0) > 0 && !/prologue/i.test(pointTitle(p)))
}

/** The active profile's furthest save, where "you are" in the story. */
function currentPoint(): StoryPoint | undefined {
  const active = new Set(pointState?.line?.active ?? [])
  return points().filter(p => active.has(p.id) && p.chapter).sort((a, b) => (b.percent ?? 0) - (a.percent ?? 0))[0]
}

/** The main mission after `mission` in play order. */
function missionAfter(mission: string, missions: StoryMission[]): StoryMission | undefined {
  const main = missions.filter(m => !m.optional)
  const at = main.findIndex(m => m.id === mission)
  return at >= 0 ? main[at + 1] : undefined
}

export async function refreshStoryPoints(): Promise<void> {
  const dataDir = state.config.paths.dataDir
  if (!dataDir) return
  const mine = ++pointRequest
  try {
    const line = await listStoryPoints(dataDir)
    const keep = pointState?.dataDir === dataDir ? pointState : undefined
    if (mine === pointRequest) pointState = { dataDir, line, showAll: keep?.showAll, chapter: keep?.chapter }
  } catch (error) {
    if (mine === pointRequest) pointState = { dataDir, error: String(error) }
  }
  if (state.tab === 'Saves') views.renderPane()
}

function pointRow(point: StoryPoint, disabled: string, missions: Map<string, StoryMission>): string {
  const pct = Math.max(0, Math.min(100, point.percent ?? 0))
  const next = point.upNext ? missions.get(point.upNext) : undefined
  const where = point.chapter
    ? next ? t('Chapter {0} · before {1}', point.chapter, next.title) : t('Chapter {0}', point.chapter)
    : ''
  return `<li class="sp-point">
    <span class="sp-mark" style="--at:${pct}%"></span>
    <div class="sp-info">
      <strong><bdi>${esc(pointTitle(point))}</bdi>${point.imported ? ` <span class="runtime-tag">${tx('Added')}</span>` : ''}</strong>
      <small>${[pointPercent(point), where, saveDate(point.savedAt)].filter(Boolean).map(esc).join(' · ')}</small>
    </div>
    <div class="runtime-actions">
      <button type="button" class="btn sm" data-action="point-start" data-point="${esc(point.id)}"${disabled}>${tx('New profile from here')}</button>
      <button type="button" class="btn sm ghost" data-action="point-remove" data-point="${esc(point.id)}" aria-label="${esc(t('Forget {0}', pointTitle(point)))}"${disabled}>${tx('Forget')}</button>
    </div>
  </li>`
}

function renderWhere(line: StoryTimeline, disabled: string): string {
  const here = currentPoint()
  if (!here?.upNext) return ''
  const missions = line.missions
  const next = missions.find(m => m.id === here.upNext)
  const after = missionAfter(here.upNext, missions)
  const skip = after ? pointBefore(after.id) : undefined
  return `<div class="sp-where">
    <div class="sp-where-copy">
      <small>${tx('Your current save')}</small>
      <strong>${esc(t('Chapter {0} · up next: {1}', here.chapter ?? '—', next?.title ?? here.upNext))}</strong>
      <small>${esc(pointPercent(here))}</small>
    </div>
    ${skip && after ? `<button type="button" class="btn sm primary" data-action="point-start" data-point="${esc(skip.id)}"${disabled}>${tx('Skip to {0}', after.title)}</button>`
      : after ? `<small class="sp-muted">${tx('To skip this mission, a save from just before {0} is needed.', after.title)}</small>` : ''}
  </div>`
}

function renderMissionPicker(line: StoryTimeline, disabled: string): string {
  if (!line.missions.length) return ''
  const chapters = [...new Set(line.missions.map(m => m.chapter))].sort((a, b) => a - b)
  const here = currentPoint()
  const chosen = pointState?.chapter ?? here?.chapter ?? chapters[0]
  const done = new Set(here?.done ?? [])
  const tabs = chapters.map(n => {
    const reachable = line.missions.filter(m => m.chapter === n && pointBefore(m.id)).length
    return `<button type="button" class="seg-btn" role="radio" aria-checked="${n === chosen}" data-action="point-chapter" data-chapter="${n}"
      tabindex="${n === chosen ? 0 : -1}">${esc(t('Chapter {0}', n))}${reachable ? ` <small>${reachable}</small>` : ''}</button>`
  }).join('')
  const rows = line.missions.filter(m => m.chapter === chosen).map(m => {
    const start = pointBefore(m.id)
    const status = start
      ? `<button type="button" class="btn sm" data-action="point-start" data-point="${esc(start.id)}"${disabled}>${tx('Start here')}</button>
         <small class="sp-muted">${esc(pointPercent(start))}</small>`
      : done.has(m.id) ? `<small class="sp-muted">${tx('Done in your save')}</small>`
      : `<small class="sp-muted">${tx('No save here yet')}</small>`
    return `<li class="sp-mission${start ? ' ready' : ''}${here?.upNext === m.id ? ' here' : ''}">
      <span class="sp-order">${m.order}</span>
      <span class="sp-mission-title"><bdi>${esc(m.title)}</bdi>${m.optional ? ` <span class="runtime-tag">${tx('Side')}</span>` : ''}${here?.upNext === m.id ? ` <span class="runtime-tag">${tx('You are here')}</span>` : ''}</span>
      <span class="sp-mission-act">${status}</span>
    </li>`
  }).join('')
  return `<div class="sp-picker">
    <div class="segmented sp-chapters" role="radiogroup" aria-label="${tx('Chapter')}">${tabs}</div>
    <ol class="sp-missions">${rows}</ol>
    <p class="runtime-detail">${tx('Start here uses a save the game made just before that mission, so the story picks up exactly there. Missions get a save as you play them, or add saves from another install or a save pack.')}</p>
  </div>`
}

export function renderStoryPointsSection(): string {
  const dataDir = state.config.paths.dataDir
  const ours = pointState?.dataDir === dataDir ? pointState : undefined
  const disabled = pointBlocked() ? ' disabled' : ''
  const line = ours?.line
  const list = line?.points ?? []
  const shown = ours?.showAll ? list : list.slice(-8)
  const skip = afterPrologue()
  const missions = new Map((line?.missions ?? []).map(m => [m.id, m]))
  return `<section aria-labelledby="story-points-heading" class="sp-section">
    <div class="card-head">
      <h2 class="card-title" id="story-points-heading">${tx('Start from any mission')}</h2>
      <div class="runtime-actions">
        <button type="button" class="btn sm" data-action="point-new-game"${disabled}>${tx('New game')}</button>
        ${skip ? `<button type="button" class="btn sm" data-action="point-start" data-point="${esc(skip.id)}"${disabled}>${tx('Skip the prologue')}</button>` : ''}
        <button type="button" class="btn sm" data-action="point-import-folder"${disabled}>${tx('Add saves…')}</button>
        <button type="button" class="btn sm" data-action="point-import-zip"${disabled}>${tx('Add a save pack (.zip)…')}</button>
      </div>
    </div>
    <p class="runtime-detail">${tx('Pick a chapter and a mission to start a new profile there, or skip the mission you are on. Every story save Moonshine sees is kept for this, from your saves, other profiles and backups; your other profiles are not touched.')}</p>
    ${ours?.error ? `<p class="runtime-files-note" role="alert">${esc(backendText(ours.error))}</p>`
      : !line ? `<p class="save-empty">${tx('Looking for story saves…')}</p>`
      : `${line.needsKey ? `<p class="runtime-files-note">${tx('Get the save key under Story saves above to see the chapter and mission of each save.')}</p>` : ''}
        ${renderWhere(line, disabled)}
        ${renderMissionPicker(line, disabled)}
        ${!list.length ? `<p class="save-empty">${tx('No story points yet. They appear once the game has saved.')}</p>` : `
        <details class="sp-all">
          <summary>${tx('All kept saves ({0})', list.length)}</summary>
          <ol class="sp-list">${shown.map(p => pointRow(p, disabled, missions)).join('')}</ol>
          ${list.length > shown.length ? `<button type="button" class="link-btn" data-action="point-show-all">${tx('Show all {0} points', list.length)}</button>` : ''}
        </details>`}`}
    <p class="runtime-detail sp-muted">${tx('Why not any mission from nothing? A save\u2019s story is the game\u2019s own record of hundreds of steps, not a mission number, so Moonshine only starts from saves the game wrote. Changing the % or chapter alone would leave the story and the save disagreeing.')}</p>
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
  const point = points().find(p => p.id === id)
  if (name === 'point-chapter') {
    if (pointState) pointState.chapter = Number(trigger?.dataset.chapter)
    views.renderPane()
    document.querySelector<HTMLElement>(`[data-action="point-chapter"][data-chapter="${trigger?.dataset.chapter}"]`)?.focus()
  } else if (name === 'point-import-folder' || name === 'point-import-zip') {
    const zip = name === 'point-import-zip'
    const chosen = await open(zip
      ? { title: t('Choose a save pack'), multiple: false, directory: false, filters: [{ name: t('Zip archive'), extensions: ['zip'] }] }
      : { title: t('Choose a folder with saves'), multiple: false, directory: true })
    if (typeof chosen !== 'string') return
    const added = await changePoints(dataDir => importStoryPoints(dataDir, chosen))
    if (added !== undefined) {
      setNotice(added ? t('Added {0} saves to the timeline.', added) : t('Those saves are already on the timeline.'))
      await refreshStoryPoints()
    }
  } else if (name === 'point-show-all') {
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
    await changePoints(dataDir => removeStoryPoint(dataDir, point.id))
    await refreshStoryPoints()
  }
}
