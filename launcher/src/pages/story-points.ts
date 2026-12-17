import { open } from '@tauri-apps/plugin-dialog'
import {
  importStoryPoints, listStoryPoints, listStorySaves, readSaveStory, removeStoryPoint, setSaveStory, startProfileFromPoint,
  type StoryMission, type StoryPoint, type StorySave, type StoryTimeline, type StoryView,
} from '../api/save-editor'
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

interface StoryState {
  dataDir: string
  line?: StoryTimeline
  error?: string
  saves?: StorySave[]
  save?: string
  view?: StoryView
  viewError?: string
  chapter?: number
  showAll?: boolean
}

let story: StoryState | undefined
let request = 0
let busy = false

function blocked(): boolean {
  return busy || !!state.setupBusy || state.updateInstalling || state.runtimeBusy || isBusyProcess()
}

function bareTitle(title: string): string {
  return title.replace(/^\(Autosave\)\s*/, '')
}

function percentText(percent: number | null | undefined): string {
  return percent == null ? '—' : t('{0}%', percent.toLocaleString(getLanguage(), { maximumFractionDigits: 2 }))
}

function chapterName(n: number): string {
  return n === 0 ? t('Prologue') : t('Chapter {0}', n)
}

function points(): StoryPoint[] {
  return story?.line?.points ?? []
}

function missions(): StoryMission[] {
  return story?.view?.missions ?? story?.line?.missions ?? []
}

/** The earliest kept save past the prologue, for a playthrough that skips it. */
function afterPrologue(): StoryPoint | undefined {
  return points().filter(p => (p.chapter ?? 0) >= 1).sort((a, b) => (a.percent ?? 0) - (b.percent ?? 0))[0]
}

/** The newest autosave, or the newest save when there is none. */
function defaultSave(saves: StorySave[]): string | undefined {
  return (saves.find(s => s.autosave) ?? saves[0])?.id
}

async function readView(dataDir: string, id: string, mine: number): Promise<void> {
  try {
    const view = await readSaveStory(dataDir, state.config.paths.gameDir, id)
    if (mine === request && story) { story.view = view; story.viewError = undefined }
  } catch (error) {
    if (mine === request && story) { story.view = undefined; story.viewError = String(error) }
  }
}

export async function refreshStoryPoints(): Promise<void> {
  const dataDir = state.config.paths.dataDir
  if (!dataDir) return
  const mine = ++request
  const keep = story?.dataDir === dataDir ? story : undefined
  const next: StoryState = { dataDir, chapter: keep?.chapter, showAll: keep?.showAll, save: keep?.save, view: keep?.view }
  try {
    const [line, saves] = await Promise.all([
      listStoryPoints(dataDir, state.config.paths.gameDir),
      listStorySaves(dataDir).catch(() => [] as StorySave[]),
    ])
    next.line = line
    next.saves = saves
    if (!next.save || !saves.some(s => s.id === next.save)) next.save = defaultSave(saves)
  } catch (error) {
    next.error = String(error)
  }
  if (mine !== request) return
  story = next
  if (next.save && !next.line?.needsKey && !next.line?.storyError) await readView(dataDir, next.save, mine)
  if (state.tab === 'Saves') views.renderPane()
}

function saveLabel(save: StorySave): string {
  return `${bareTitle(save.title)} · ${save.autosave ? t('Autosave') : t('Slot {0}', save.index)} · ${percentText(save.percent)}`
}

function renderWhere(view: StoryView, disabled: string): string {
  const byId = new Map(view.missions.map(m => [m.id, m]))
  const next = view.position.upNext.map(id => byId.get(id)).filter((m): m is StoryMission => !!m)
  const main = next.filter(m => !m.optional)
  const shown = (main.length ? main : next).slice(0, 3)
  return `<div class="sp-where">
    <div class="sp-where-copy">
      <small>${tx('This save')}</small>
      <strong>${esc(chapterName(view.position.chapter))} · ${esc(percentText(view.percent))}</strong>
      <small>${next.length ? esc(t('Up next: {0}', next.map(m => m.title).join(', '))) : tx('Nothing is up next yet: the game starts the next mission once a call, text or timer in the world fires.')}</small>
    </div>
    <div class="runtime-actions">
      ${shown.map(m => `<button type="button" class="btn sm primary" data-action="story-skip" data-mission="${esc(m.id)}"${disabled}>${tx('Skip {0}', m.title)}</button>`).join('')}
    </div>
  </div>`
}

function renderMissions(view: StoryView, disabled: string): string {
  const list = view.missions
  const chapters = [...new Set(list.map(m => m.chapter))].sort((a, b) => a - b)
  const chosen = chapters.includes(story?.chapter ?? -1) ? story!.chapter! : view.position.chapter
  const done = new Set(view.position.done)
  const next = new Set(view.position.upNext)
  const tabs = chapters.map(n => {
    const all = list.filter(m => m.chapter === n)
    const finished = all.filter(m => done.has(m.id)).length
    return `<button type="button" class="seg-btn" role="radio" aria-checked="${n === chosen}" data-action="point-chapter" data-chapter="${n}"
      tabindex="${n === chosen ? 0 : -1}">${esc(chapterName(n))} <small>${finished}/${all.length}</small></button>`
  }).join('')
  const rows = list.filter(m => m.chapter === chosen).map(m => {
    const isNext = next.has(m.id)
    const isDone = done.has(m.id)
    const tags = [
      m.optional ? `<span class="runtime-tag">${tx('Side')}</span>` : '',
      isNext ? `<span class="runtime-tag">${tx('Up next')}</span>` : '',
      isDone ? `<span class="runtime-tag ok">${tx('Done')}</span>` : '',
    ].join(' ')
    const act = isNext
      ? `<button type="button" class="btn sm" data-action="story-skip" data-mission="${esc(m.id)}"${disabled}>${tx('Skip')}</button>`
      : `<button type="button" class="btn sm" data-action="story-to" data-mission="${esc(m.id)}"${disabled}>${tx('Play from here')}</button>`
    return `<li class="sp-mission ready${isNext ? ' here' : ''}${isDone ? ' done' : ''}">
      <span class="sp-order">${m.order}</span>
      <span class="sp-mission-title"><bdi>${esc(m.title)}</bdi> ${tags}</span>
      <span class="sp-mission-act">${act}</span>
    </li>`
  }).join('')
  return `<div class="sp-picker">
    <div class="segmented sp-chapters" role="radiogroup" aria-label="${tx('Chapter')}">${tabs}</div>
    <ol class="sp-missions">${rows}</ol>
    <p class="runtime-detail sp-muted">${tx('Play from here makes that mission the next one in this save. Missions before it count as passed: the story, chapter and completion move on, but money, weapons and other rewards those missions hand out are not added. The save editor can add those.')}</p>
  </div>`
}

function pointRow(point: StoryPoint, disabled: string): string {
  const pct = Math.max(0, Math.min(100, point.percent ?? 0))
  const next = point.upNext ? missions().find(m => m.id === point.upNext) : undefined
  const where = point.chapter != null ? next ? t('{0} · before {1}', chapterName(point.chapter), next.title) : chapterName(point.chapter) : ''
  return `<li class="sp-point">
    <span class="sp-mark" style="--at:${pct}%"></span>
    <div class="sp-info">
      <strong><bdi>${esc(bareTitle(point.title))}</bdi>${point.imported ? ` <span class="runtime-tag">${tx('Added')}</span>` : ''}</strong>
      <small>${[percentText(point.percent), where, saveDate(point.savedAt)].filter(Boolean).map(esc).join(' · ')}</small>
    </div>
    <div class="runtime-actions">
      <button type="button" class="btn sm" data-action="point-start" data-point="${esc(point.id)}"${disabled}>${tx('New profile from here')}</button>
      <button type="button" class="btn sm ghost" data-action="point-remove" data-point="${esc(point.id)}" aria-label="${esc(t('Forget {0}', bareTitle(point.title)))}"${disabled}>${tx('Forget')}</button>
    </div>
  </li>`
}

function renderKept(disabled: string): string {
  const list = points()
  const shown = story?.showAll ? list : list.slice(-8)
  return `<details class="sp-all">
    <summary>${tx('Kept saves ({0})', list.length)}</summary>
    <p class="runtime-detail">${tx('Moonshine keeps a copy of every story save it sees, from your saves, other profiles and backups. Start a separate profile from any of them; your current saves are not touched.')}</p>
    <div class="runtime-actions">
      <button type="button" class="btn sm" data-action="point-import-folder"${disabled}>${tx('Add saves…')}</button>
      <button type="button" class="btn sm" data-action="point-import-zip"${disabled}>${tx('Add a save pack (.zip)…')}</button>
    </div>
    ${list.length ? `<ol class="sp-list">${shown.map(p => pointRow(p, disabled)).join('')}</ol>
      ${list.length > shown.length ? `<button type="button" class="link-btn" data-action="point-show-all">${tx('Show all {0} points', list.length)}</button>` : ''}`
      : `<p class="save-empty">${tx('No story points yet. They appear once the game has saved.')}</p>`}
  </details>`
}

export function renderStoryPointsSection(): string {
  const dataDir = state.config.paths.dataDir
  const ours = story?.dataDir === dataDir ? story : undefined
  const disabled = blocked() ? ' disabled' : ''
  const line = ours?.line
  const saves = ours?.saves ?? []
  const skip = afterPrologue()
  const view = ours?.view && ours.view.missions.length ? ours.view : undefined
  const body = ours?.error ? `<p class="runtime-files-note" role="alert">${esc(backendText(ours.error))}</p>`
    : !line ? `<p class="save-empty">${tx('Reading the story…')}</p>`
    : line.needsKey ? `<p class="runtime-files-note">${tx('Get the save key under Story saves above to read and change where your saves are in the story.')}</p>`
    : line.storyError ? `<p class="runtime-files-note" role="alert">${tx('The story could not be read from the game files: {0}', backendText(line.storyError))}</p>`
    : !saves.length ? `<p class="save-empty">${tx('No story saves yet. Play until the game saves, then come back.')}</p>`
    : `<label class="sp-save">
        <span>${tx('Save to change')}</span>
        <select id="story-save-select"${disabled}>${saves.map(s => `<option value="${esc(s.id)}"${s.id === ours?.save ? ' selected' : ''}>${esc(saveLabel(s))}</option>`).join('')}</select>
      </label>
      ${ours?.viewError ? `<p class="runtime-files-note" role="alert">${esc(backendText(ours.viewError))}</p>`
        : !view ? `<p class="save-empty">${tx('Reading the story…')}</p>`
        : `${renderWhere(view, disabled)}${renderMissions(view, disabled)}`}`
  return `<section aria-labelledby="story-points-heading" class="sp-section">
    <div class="card-head">
      <h2 class="card-title" id="story-points-heading">${tx('Story and missions')}</h2>
      <div class="runtime-actions">
        <button type="button" class="btn sm" data-action="point-new-game"${disabled}>${tx('New game')}</button>
        ${skip ? `<button type="button" class="btn sm" data-action="point-start" data-point="${esc(skip.id)}"${disabled}>${tx('Skip the prologue')}</button>` : ''}
      </div>
    </div>
    <p class="runtime-detail">${tx('Pick a save, then any mission in any chapter to play from there, or skip the mission you are on. Moonshine moves the story the way the game does, writes it as a new version of that save and backs up your saves first. Close the game before changing a save.')}</p>
    ${body}
    ${line ? renderKept(disabled) : ''}
  </section>`
}

async function change<T>(work: (dataDir: string) => Promise<T>): Promise<T | undefined> {
  const dataDir = state.config.paths.dataDir
  if (!dataDir || blocked()) return
  busy = true
  views.renderPane()
  try {
    return await work(dataDir)
  } catch (error) {
    setNotice(backendText(String(error)), true)
  } finally {
    busy = false
    if (state.tab === 'Saves') views.renderPane()
  }
}

async function moveStory(missionId: string, skip: boolean): Promise<void> {
  const view = story?.view
  const save = story?.saves?.find(s => s.id === story?.save)
  const mission = view?.missions.find(m => m.id === missionId)
  if (!view || !save || !mission) return
  const order = view.missions.findIndex(m => m.id === mission.id)
  const behind = view.position.done.includes(mission.id)
    || (view.position.upNext.length > 0 && view.position.upNext.every(id => view.missions.findIndex(m => m.id === id) > order))
  const heading = skip ? t('Skip {0}?', mission.title) : t('Play from {0}?', mission.title)
  const body = `<p>${skip
    ? tx('{0} counts as passed in {1} and the story moves on to what comes after it.', mission.title, bareTitle(save.title))
    : behind
      ? tx('{0} is behind where {1} is, so the story is played again from a new game up to it. Missions after it are no longer done.', mission.title, bareTitle(save.title))
      : tx('The missions between where {1} is and {0} count as passed, and {0} becomes the next mission.', mission.title, bareTitle(save.title))}</p>
    <p>${tx('Money, weapons and other rewards from passed missions are not added. Your saves are backed up first, so you can undo this from Backups.')}</p>
    <p>${tx('Load the save from the game menu after this.')}</p>`
  if (!await confirmAction(heading, body, skip ? t('Skip') : t('Play from here'))) return
  const moved = await change(dataDir => setSaveStory(dataDir, state.config.paths.gameDir, save.id, mission.id, skip))
  if (!moved) return
  const next = moved.position.upNext.map(id => view.missions.find(m => m.id === id)?.title).filter(Boolean)
  setNotice(next.length
    ? t('{0} is now at {1} ({2}). Up next: {3}.', bareTitle(moved.title), chapterName(moved.position.chapter), percentText(moved.percent), next.join(', '))
    : t('{0} is now at {1} ({2}).', bareTitle(moved.title), chapterName(moved.position.chapter), percentText(moved.percent)))
  if (story) story.chapter = moved.position.chapter
  await refreshStoryPoints()
}

export async function runStoryPointAction(name: string, trigger?: HTMLElement): Promise<void> {
  const id = trigger?.dataset.point ?? ''
  const point = points().find(p => p.id === id)
  if (name === 'point-chapter') {
    if (story) story.chapter = Number(trigger?.dataset.chapter)
    views.renderPane()
    document.querySelector<HTMLElement>(`[data-action="point-chapter"][data-chapter="${trigger?.dataset.chapter}"]`)?.focus()
  } else if (name === 'story-to' || name === 'story-skip') {
    await moveStory(trigger?.dataset.mission ?? '', name === 'story-skip')
  } else if (name === 'point-import-folder' || name === 'point-import-zip') {
    const zip = name === 'point-import-zip'
    const chosen = await open(zip
      ? { title: t('Choose a save pack'), multiple: false, directory: false, filters: [{ name: t('Zip archive'), extensions: ['zip'] }] }
      : { title: t('Choose a folder with saves'), multiple: false, directory: true })
    if (typeof chosen !== 'string') return
    const added = await change(dataDir => importStoryPoints(dataDir, chosen))
    if (added !== undefined) {
      setNotice(added ? t('Added {0} saves to the timeline.', added) : t('Those saves are already on the timeline.'))
      await refreshStoryPoints()
    }
  } else if (name === 'point-show-all') {
    if (story) story.showAll = true
    views.renderPane()
  } else if (name === 'point-new-game') {
    const answer = await askProfileName(t('New game'), t('New game'), t('Create'), false)
    if (!answer) return
    await change(async dataDir => {
      const { createSaveProfile } = await import('../api/saves')
      await createSaveProfile(dataDir, answer.name, false)
      setNotice(t('{0} is ready. Switch to it under Save profiles, then start the game for a fresh story.', answer.name))
      await refreshSaveProfiles()
    })
  } else if (name === 'point-start' && point) {
    const answer = await askProfileName(t('New profile from {0}', bareTitle(point.title)), bareTitle(point.title), t('Create'), false)
    if (!answer) return
    await change(async dataDir => {
      await startProfileFromPoint(dataDir, point.id, answer.name)
      setNotice(t('{0} is ready. Switch to it under Save profiles, then load the save from the game menu.', answer.name))
      await refreshSaveProfiles()
    })
  } else if (name === 'point-remove' && point) {
    if (!await confirmAction(t('Forget {0}?', bareTitle(point.title)), `<p>${tx('Only this copy is removed. Your saves and profiles stay as they are.')}</p>`, t('Forget'))) return
    await change(dataDir => removeStoryPoint(dataDir, point.id))
    await refreshStoryPoints()
  }
}

document.addEventListener('change', event => {
  const select = event.target
  if (!(select instanceof HTMLSelectElement) || select.id !== 'story-save-select' || !story) return
  story.save = select.value
  story.view = undefined
  story.viewError = undefined
  views.renderPane()
  const mine = ++request
  void readView(story.dataDir, select.value, mine).then(() => { if (state.tab === 'Saves') views.renderPane() })
})
