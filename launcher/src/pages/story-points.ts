import { open } from '@tauri-apps/plugin-dialog'
import {
  armInGame, finishedInGame, jumpInGame, MISSION_RUNNING, saveInGame, setLeadInGame, type Lead, gameLinkStatus, goToStartInGame, installGameLink, driveInGame, moveProgress, reportInGame, type Progress, passInGame, revealInGame, storySteps, storyTool, switchCharacterInGame, type GameLink, type StoryStep,
  importStoryPoints, listStoryPoints, listStorySaves, newStorySave, readSaveStory, removeStoryPoint, setSaveStory, startProfileFromPoint,
  type StoryMission, type StoryPoint, type StorySave, type StoryTimeline, type StoryView,
} from '../api/save-editor'
import { backendText } from '../backend-text'
import { leadKey, MISSION_LEADS } from './story-leads'
import { confirmAction } from '../confirm'
import { setNotice } from '../feedback'
import { getLanguage, t } from '../i18n'
import { isBusyProcess, tx } from '../render'
import { state } from '../state'
import { esc } from '../ui'
import { views } from '../views'
import { backupSaves, backupSavesInGame, switchSaveProfile, type SaveProfile } from '../api/saves'
import { askProfileName, markProfileOpened, refreshSaveProfiles } from './save-profiles'
import { saveDate } from './saves/confirm'
import { group, openGroup } from './saves/group'

/** What a mission button changes: the running game, the picked save, or a new save in its own profile. */
type Target = 'game' | 'save' | 'new'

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
  target?: Target
  sides?: boolean
  /** A move picked on the mission list, written only once Apply to save is pressed. */
  pending?: { mission: string; skip: boolean }
  /** What the last applied move did, kept on screen until the next pick. */
  done?: string
  link?: GameLink
  checking?: boolean
  /** A jump the game is running now. */
  progress?: Progress
  moved?: { ok: boolean; title: string; text: string }
  jumping?: { mission: string; title: string; since: number; armed: string[]; finished: Set<string>; midMission: boolean; then?: { id: string; title: string }; lead?: Lead; start: boolean }
  /** What the last story tool printed. */
  toolOut?: { title: string; lines: string[] }
}

let steps: StoryStep[] = []

let story: StoryState | undefined
let request = 0
let busy = false

/** Save files are changed only with the game closed; the in-game tools need it running. */
function blocked(live = false): boolean {
  return busy || !!state.setupBusy || state.updateInstalling || state.runtimeBusy || (!live && isBusyProcess())
}

/** The game's own list counts the prologue into chapter 1; the launcher's missions know the prologue apart. */
function stepChapter(step: StoryStep): string {
  const ours = missions().find(m => nodeHex(m.id) === step.node)
  return chapterName(ours ? ours.chapter : step.chapter)
}

function stepTitle(node: string): string {
  const step = steps.find(s => s.node === node)
  const ours = missions().find(m => nodeHex(m.id) === node)
  return ours?.title || step?.title || t('Story step {0}', node)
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

/** The mission a chapter opens with. */
function chapterStart(n: number): StoryMission | undefined {
  const list = missions().filter(m => m.chapter === n)
  return list.find(m => !m.optional) ?? list[0]
}

/** A kept save the game wrote right after the prologue, waiting on chapter 2's first mission. The game's own list
 *  counts the prologue as chapter 1. A save further into chapter 2 would skip missions, so it doesn't count. */
function afterPrologue(): StoryPoint | undefined {
  const first = chapterStart(2)?.id
  if (!first) return undefined
  return points().filter(p => p.upNext === first).sort((a, b) => (a.percent ?? 0) - (b.percent ?? 0))[0]
}

/** The newest autosave, or the newest save when there is none. */
function defaultSave(saves: StorySave[]): string | undefined {
  return (saves.find(s => s.autosave) ?? saves[0])?.id
}

function storyReady(): boolean {
  const line = story?.line
  return !!line && !line.needsKey && !line.storyError && line.missions.length > 0
}

function target(): Target {
  const chosen = story?.target ?? 'game'
  return chosen === 'save' && !story?.saves?.length ? 'game' : chosen
}

/** ViceHook names story nodes in 8 hex digits; mission ids are `m` and the node in decimal. */
function nodeHex(id: string): string {
  return Number(id.slice(1)).toString(16).toUpperCase().padStart(8, '0')
}

function runningNow(m: StoryMission): boolean {
  return !!story?.link?.active.includes(nodeHex(m.id))
}

function linkReady(): boolean {
  const link = story?.link
  return !!link?.connected && link.storyReady && !story?.jumping
}

async function checkLink(): Promise<void> {
  if (!story || story.checking) return
  story.checking = true
  try {
    if (!steps.length) steps = await storySteps()
    story.link = await gameLinkStatus(state.config)
  } catch (error) {
    story.link = { installed: false, linkOn: false, connected: false, storyReady: false, active: [], busy: false, problem: String(error) }
  } finally {
    if (story) story.checking = false
  }
  if (state.tab === 'Saves') views.renderPane()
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
  const next: StoryState = {
    dataDir, chapter: keep?.chapter, showAll: keep?.showAll, save: keep?.save, view: keep?.view, target: keep?.target, sides: keep?.sides,
    pending: keep?.pending, done: keep?.done, link: keep?.link, jumping: keep?.jumping,
  }
  try {
    const [line, saves] = await Promise.all([
      listStoryPoints(dataDir, state.config.paths.gameDir),
      listStorySaves(dataDir).catch(() => [] as StorySave[]),
    ])
    next.line = line
    next.saves = saves
    if (!next.save || !saves.some(s => s.id === next.save)) { next.save = defaultSave(saves); next.pending = undefined }
  } catch (error) {
    next.error = String(error)
  }
  if (mine !== request) return
  story = next
  if (next.save && !next.line?.needsKey && !next.line?.storyError) await readView(dataDir, next.save, mine)
  if (state.tab === 'Saves') views.renderPane()
  if (target() === 'game' && !next.jumping) await checkLink()
}

/** Opens the story section on one save, from the save editor. */
export async function pickStorySave(id: string): Promise<void> {
  if (story) {
    story.save = id
    story.target = 'save'
    story.view = undefined
  }
  await refreshStoryPoints()
  openGroup('story-points')
  const heading = document.getElementById('story-points-heading')
  heading?.scrollIntoView({ block: 'start' })
  heading?.focus()
}

export function slotName(save: StorySave): string {
  if (save.autosave) return t('Autosave')
  const n = Number(save.slot.slice(4))
  return Number.isFinite(n) ? t('Slot {0}', n + 1) : save.slot
}

function saveLabel(save: StorySave): string {
  return `${bareTitle(save.title)} · ${slotName(save)} · ${percentText(save.percent)}`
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

function moveHeading(mission: StoryMission, skip: boolean): string {
  return skip ? t('Skip {0}', mission.title) : t('Play from {0}', mission.title)
}

function renderDone(): string {
  return story?.done ? `<div class="sp-done" role="status"><strong>${tx('Save updated')}</strong><span>${esc(story.done)}</span></div>` : ''
}

function renderPending(disabled: string): string {
  const pick = story?.pending
  const mission = pick ? missions().find(m => m.id === pick.mission) : undefined
  const save = story?.saves?.find(s => s.id === story?.save)
  if (!pick || !mission || !save) return ''
  return `<div class="sp-pending" role="region" aria-label="${tx('Changes')}">
    <div class="sp-pending-copy">
      <strong><span class="se-unsaved">${tx('Unsaved changes')}</span> ${esc(moveHeading(mission, pick.skip))}</strong>
      <small>${tx('Nothing changes in {0} until you press Apply to save.', slotName(save))}</small>
    </div>
    <button type="button" class="btn sm ghost" data-action="story-cancel"${disabled}>${tx('Cancel')}</button>
    <button type="button" class="btn sm primary" data-action="story-apply" id="story-apply"${disabled}>${tx('Apply to save')}</button>
  </div>`
}

function renderLink(disabled: string): string {
  return renderMoved() + linkState(disabled)
}

/** Green when the last move got there, yellow-red when it stopped, until the next move. */
function renderMoved(): string {
  const moved = story?.moved
  if (!moved || story?.jumping) return ''
  return `<div class="sp-link ${moved.ok ? 'ok' : 'warn'}" role="status">
    <div class="sp-link-copy">
      <strong>${esc(moved.ok ? t('Done: {0}', moved.title) : t('Stopped on the way to {0}', moved.title))}</strong>
      <small>${esc(moved.text)}</small>
    </div>
  </div>`
}

function progressLines(): string {
  const lines = story?.progress?.lines.slice(-4) ?? []
  return lines.map(l => `<small class="sp-log">${esc(l)}</small>`).join('')
}

function linkState(disabled: string): string {
  const link = story?.link
  const off = story?.checking ? ' disabled' : disabled
  const check = `<button type="button" class="btn sm" data-action="story-link-check"${off}>${tx(story?.checking ? 'Checking…' : 'Check again')}</button>`
  if (!link) return `<div class="sp-link"><p class="save-empty">${tx('Looking for the game…')}</p></div>`
  if (!link.installed || !link.linkOn) {
    return `<div class="sp-link warn">
      <div class="sp-link-copy">
        <strong>${tx(link.installed ? 'Turn on the game link' : 'Install the game link')}</strong>
        <small>${tx('Moving the story for real is done by the game itself, through ViceHook, a free story tool for this game (MIT licence, by 0x000NULL). Moonshine downloads version 0.14.2 from its GitHub page (8.6 MB), checks the file and puts it in the mods folder. Close the game first.')}</small>
      </div>
      <button type="button" class="btn sm primary" data-action="story-link-install"${disabled}>${tx(link.installed ? 'Turn on the game link' : 'Download and install')}</button>
    </div>`
  }
  if (story?.jumping) {
    const secs = Math.round((Date.now() - story.jumping.since) / 1000)
    return `<div class="sp-link busy" role="status">
      <div class="sp-link-copy">
        <strong>${tx('Moving the story to {0}…', story.jumping.title)}</strong>
        <small>${tx('The game is jumping its story there ({0} s). Keep the game unpaused until this says it is done.', secs)}</small>
        ${progressLines()}
        ${(() => { const at = missions().filter(runningNow).map(m => m.title); return at.length ? `<small>${tx('Now at: {0}', at.join(', '))}</small>` : '' })()}
      </div>
    </div>`
  }
  if (!link.connected) {
    return `<div class="sp-link">
      <div class="sp-link-copy">
        <strong>${tx('The game is not running')}</strong>
        <small>${tx('Start the game with Play, load the save you want to move and wait until you can walk around. If the game was already open when the link was installed, restart it.')}</small>
      </div>
      ${check}
    </div>`
  }
  if (!link.storyReady) {
    return `<div class="sp-link">
      <div class="sp-link-copy">
        <strong>${tx('The game is running, the story is not ready yet')}</strong>
        <small>${tx('Load a save and wait until you can move. {0}', link.problem ?? '')}</small>
      </div>
      ${check}
    </div>`
  }
  return `<div class="sp-link ok">
    <div class="sp-link-copy">
      <strong>${tx('Connected to the game')}</strong>
      <small>${tx('Pick a mission and the game moves its own story there: the missions before it are passed the way the game passes them, so safehouses, phone apps, contacts and objectives match, and the game saves on its own. Do it from free roam, not during a mission or cutscene.')}</small>
    </div>
    ${check}
  </div>`
}

function renderOptions(disabled: string, live: string): string {
  const mode = target()
  const canNew = storyReady()
  const choice = (value: Target, label: string, off: boolean) =>
    `<button type="button" class="seg-btn" role="radio" aria-checked="${mode === value}" data-action="story-target" data-value="${value}"${off ? ' disabled' : live}>${tx(label)}</button>`
  return `<div class="sp-options">
    <div class="sp-option">
      <span>${tx('Change')}</span>
      <div class="segmented" role="radiogroup" aria-label="${tx('Change')}">
        ${choice('game', 'In the game', false)}${choice('save', 'This save', !story?.saves?.length)}${choice('new', 'A new save', !canNew)}
      </div>
    </div>
    ${mode === 'game' ? '' : `<label class="se-check inline"><input type="checkbox" data-story-sides${story?.sides ? ' checked' : ''}${disabled}>
      <span>${tx('Also pass the side missions before it')}</span></label>`}
  </div>
  ${mode !== 'game' && isBusyProcess() ? `<p class="runtime-files-note" role="status">${tx('The game is running, so save files can\'t be changed now: the game writes its own copy over them. Use In the game to move the story of the game you are playing.')}</p>` : ''}
  ${mode === 'save' ? `<p class="runtime-detail sp-muted">${tx('This save changes the save file without the game. The story position moves, but what the skipped missions set up in the world (safehouses, phone apps, contacts) does not. For a real move, use In the game.')}</p>` : ''}
  ${mode === 'new' ? `<p class="runtime-detail sp-muted">${tx('A new save is made from nothing in its own profile, with the story set to the mission you pick. Moonshine switches to that profile, so the save is ready to edit under Story saves or to load from the game menu. To make everything in the world match too, load it in the game and move the story there with In the game.')}</p>` : ''}`
}

function renderJump(disabled: string): string {
  const chapters = [...new Set(missions().map(m => m.chapter))].sort((a, b) => a - b)
  const buttons = chapters.map(n => {
    const first = chapterStart(n)
    return first ? `<button type="button" class="btn sm" data-action="story-to" data-mission="${esc(first.id)}"
      title="${esc(first.title)}"${disabled}>${esc(chapterName(n))}</button>` : ''
  }).join('')
  return `<div class="sp-jump">
    <span>${tx('Start of')}</span>
    <div class="runtime-actions">${buttons}</div>
  </div>`
}

function renderMissions(view: StoryView | undefined, disabled: string): string {
  const list = missions()
  const mode = target()
  const chapters = [...new Set(list.map(m => m.chapter))].sort((a, b) => a - b)
  const here = view?.position.chapter ?? chapters[0] ?? 0
  const chosen = chapters.includes(story?.chapter ?? -1) ? story!.chapter! : here
  const done = new Set(mode === 'save' ? view?.position.done ?? [] : [])
  const next = new Set(mode === 'save' ? view?.position.upNext ?? [] : [])
  const live = mode === 'game' ? linkReady() : false
  const liveOff = live ? disabled : ' disabled'
  const tabs = chapters.map(n => {
    const all = list.filter(m => m.chapter === n)
    const finished = all.filter(m => done.has(m.id)).length
    return `<button type="button" class="seg-btn" role="radio" aria-checked="${n === chosen}" data-action="point-chapter" data-chapter="${n}"
      tabindex="${n === chosen ? 0 : -1}">${esc(chapterName(n))} <small>${mode === 'save' ? `${finished}/${all.length}` : all.length}</small></button>`
  }).join('')
  const rows = list.filter(m => m.chapter === chosen).map(m => {
    const isNext = next.has(m.id) || (mode === 'game' && runningNow(m))
    const isDone = done.has(m.id)
    const picked = mode === 'save' && story?.pending?.mission === m.id
    const tags = [
      m.optional ? `<span class="runtime-tag">${tx('Side')}</span>` : '',
      picked ? `<span class="runtime-tag warn">${tx('Picked')}</span>` : '',
      isNext ? `<span class="runtime-tag">${tx('Up next')}</span>` : '',
      isDone ? `<span class="runtime-tag ok">${tx('Done')}</span>` : '',
    ].join(' ')
    const act = mode === 'game'
      ? runningNow(m)
        ? `<button type="button" class="btn sm" data-action="story-live-pass" data-mission="${esc(m.id)}"${liveOff}>${tx('Pass in game')}</button>`
        : `<button type="button" class="btn sm" data-action="story-to" data-mission="${esc(m.id)}"${liveOff}>${tx('Go here in game')}</button>`
      : mode === 'new'
      ? `<button type="button" class="btn sm" data-action="story-to" data-mission="${esc(m.id)}"${disabled}>${tx('New save here')}</button>`
      : isNext
        ? `<button type="button" class="btn sm" data-action="story-skip" data-mission="${esc(m.id)}"${disabled}>${tx('Skip')}</button>`
        : `<button type="button" class="btn sm" data-action="story-to" data-mission="${esc(m.id)}"${disabled}>${tx('Play from here')}</button>`
    return `<li class="sp-mission ready${isNext ? ' here' : ''}${isDone ? ' done' : ''}${picked ? ' picked' : ''}">
      <span class="sp-order">${m.order}</span>
      <span class="sp-mission-title"><bdi>${esc(m.title)}</bdi> ${tags}</span>
      <span class="sp-mission-act">${act}</span>
    </li>`
  }).join('')
  return `<div class="sp-picker">
    <div class="segmented sp-chapters" role="radiogroup" aria-label="${tx('Chapter')}">${tabs}</div>
    <ol class="sp-missions">${rows}</ol>
    ${mode !== 'save' ? '' : `<p class="runtime-detail sp-muted">${tx('Play from here makes that mission the next one in this save. Missions before it count as passed: the story, chapter and completion move on, but money, weapons and other rewards those missions hand out are not added. The save editor can add those.')}</p>`}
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
      <button type="button" class="btn sm danger" data-action="point-remove" data-point="${esc(point.id)}" aria-label="${esc(t('Forget {0}', bareTitle(point.title)))}"${disabled}>${tx('Forget this copy')}</button>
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
      <button type="button" class="btn sm" data-action="point-import-zip"${disabled}>${tx('Add a save pack (.zip, .rar or .7z)…')}</button>
    </div>
    ${list.length ? `<ol class="sp-list">${shown.map(p => pointRow(p, disabled)).join('')}</ol>
      ${list.length > shown.length ? `<button type="button" class="link-btn" data-action="point-show-all">${tx('Show all {0} points', list.length)}</button>` : ''}`
      : `<p class="save-empty">${tx('No story points yet. They appear once the game has saved.')}</p>`}
  </details>`
}

function renderTools(disabled: string): string {
  if (!linkReady() || !steps.length) return ''
  const active = new Set(story?.link?.active ?? [])
  const offered = steps.filter(s => active.has(s.node) && (s.title || missions().some(m => nodeHex(m.id) === s.node)))
  const offers = offered.length
    ? `<ul class="sp-offers">${offered.map(s => `<li>
        <span class="sp-mission-title"><bdi>${esc(stepTitle(s.node))}</bdi> <span class="runtime-tag">${esc(stepChapter(s))}</span>${s.selfStart ? ` <span class="runtime-tag">${tx('Starts by itself')}</span>` : ''}</span>
        <span class="sp-mission-act">
          ${s.start ? `<button type="button" class="btn sm" data-action="story-go-start" data-mission="${s.node}"${disabled}>${tx('Go to start')}</button>` : ''}
          <button type="button" class="btn sm" data-action="story-live-pass" data-mission="${s.node}"${disabled}>${tx('Pass')}</button>
        </span>
      </li>`).join('')}</ul>`
    : `<p class="save-empty">${tx('No named mission is on offer right now. Missions show here once the game offers them.')}</p>`
  const selfStart = steps.filter(s => s.selfStart && s.title)
  const out = story?.toolOut
  return `<div class="sp-tools">
    <h4>${tx('Missions on offer')}</h4>
    <p class="runtime-detail sp-muted">${tx('Missions the game offers right now. Pass finishes one the way completing it would; do it before the mission starts, never during it. Save first: a pass can\'t be undone.')}</p>
    ${offers}
    <details class="sp-arm">
      <summary>${tx('Missions that start by themselves ({0})', selfStart.length)}</summary>
      <p class="runtime-detail sp-muted">${tx('These start the moment the story reaches them, before you could pass them. Arm one and the game passes it on the frame it comes on. Go here in game arms them for you.')}</p>
      <ul class="sp-offers">${selfStart.map(s => `<li>
        <span class="sp-mission-title"><bdi>${esc(stepTitle(s.node))}</bdi> <span class="runtime-tag">${esc(stepChapter(s))}</span></span>
        <button type="button" class="btn sm" data-action="story-live-arm" data-mission="${s.node}"${disabled}>${tx('Arm')}</button>
      </li>`).join('')}</ul>
    </details>
    <h4>${tx('Character')}</h4>
    <p class="runtime-detail sp-muted">${tx('Switch between Jason and Lucia the way the game does, once the story has both of them. Do it on foot, in free roam.')}</p>
    <div class="runtime-actions">
      <button type="button" class="btn sm" data-action="story-switch"${disabled}>${tx('Switch to the other character')}</button>
    </div>
    <h4>${tx('Save')}</h4>
    <p class="runtime-detail sp-muted">${tx('Makes the game write its autosave now, wherever the story is.')}</p>
    <div class="runtime-actions">
      <button type="button" class="btn sm" data-action="story-save-now"${disabled}>${tx('Save the game now')}</button>
    </div>
    <div class="runtime-actions">
      <button type="button" class="btn sm" data-action="story-tool" data-tool="armed"${disabled}>${tx('Show armed missions')}</button>
      <button type="button" class="btn sm danger" data-action="story-tool" data-tool="clear"${disabled}>${tx('Clear armed missions')}</button>
      <button type="button" class="btn sm" data-action="story-tool" data-tool="status"${disabled}>${tx('Story status')}</button>
    </div>
    ${out ? `<div class="sp-tool-out" role="status"><strong>${esc(out.title)}</strong><pre>${esc(out.lines.join('\n'))}</pre></div>` : ''}
  </div>`
}

function renderBody(ours: StoryState | undefined, disabled: string, live: string): string {
  const line = ours?.line
  if (ours?.error) return `<p class="runtime-files-note" role="alert">${esc(backendText(ours.error))}</p>`
  if (!line) return `<p class="save-empty">${tx('Reading the story…')}</p>`
  if (line.needsKey) return `<p class="runtime-files-note">${tx('Get the save key under Story saves above to read and change where your saves are in the story.')}</p>`
  if (line.storyError) return `<p class="runtime-files-note" role="alert">${tx('The story could not be read from the game files: {0}', backendText(line.storyError))}</p>`
  const saves = ours?.saves ?? []
  const mode = target()
  if (mode === 'game') return `${renderOptions(disabled, live)}${renderLink(live)}${renderTools(live)}${renderJump(linkReady() ? live : ' disabled')}${renderMissions(undefined, live)}`
  const picker = mode !== 'save' ? '' : `<label class="sp-save">
      <span>${tx('Save to change')}</span>
      <select id="story-save-select"${disabled}>${saves.map(s => `<option value="${esc(s.id)}"${s.id === ours?.save ? ' selected' : ''}>${esc(saveLabel(s))}</option>`).join('')}</select>
    </label>`
  const view = ours?.view && ours.view.missions.length ? ours.view : undefined
  if (mode === 'save' && ours?.viewError) return `${renderOptions(disabled, live)}${picker}<p class="runtime-files-note" role="alert">${esc(backendText(ours.viewError))}</p>`
  if (mode === 'save' && !view) return `${renderOptions(disabled, live)}${picker}<p class="save-empty">${tx('Reading the story…')}</p>`
  return `${renderOptions(disabled, live)}${picker}
    ${mode === 'save' && view ? renderWhere(view, disabled) : ''}
    ${mode === 'save' && view ? renderDone() : ''}
    ${renderJump(disabled)}
    ${renderMissions(view, disabled)}
    ${mode === 'save' && view ? renderPending(disabled) : ''}`
}

export function renderStoryPointsSection(): string {
  const dataDir = state.config.paths.dataDir
  const ours = story?.dataDir === dataDir ? story : undefined
  const disabled = blocked() ? ' disabled' : ''
  const live = blocked(true) ? ' disabled' : ''
  return group('story-points', tx('Story and missions'), tx('Jump to any chapter or mission, or skip the one you are on.'), `<div class="sp-section">
    <p class="runtime-detail">${tx('In the game moves the story of the game you are playing, with the story system of the game itself, so everything in the world matches. This save and A new save change save files while the game is closed. Your saves are backed up first either way.')}</p>
    ${renderBody(ours, disabled, live)}
    ${ours?.line ? renderKept(disabled) : ''}
  </div>`, { headingId: 'story-points-heading' })
}

async function change<T>(work: (dataDir: string) => Promise<T>, live = false): Promise<T | undefined> {
  const dataDir = state.config.paths.dataDir
  if (!dataDir || blocked(live)) return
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

async function newSaveAt(mission: StoryMission, name = mission.title): Promise<void> {
  const answer = await askProfileName(t('New save at {0}', mission.title), name, t('Create'), false)
  if (!answer) return
  const sides = !!story?.sides
  const made = await change(async dataDir => {
    const profiles = await newStorySave(dataDir, state.config.paths.gameDir, answer.name, mission.id, sides)
    const id = profiles.find(p => p.name === answer.name && !p.active)?.id
    if (id) await switchSaveProfile(dataDir, id)
    markProfileOpened()
    return profiles
  })
  if (!made) return
  setNotice(t('{0} is now your active profile, with a save at {1}. Edit it under Story saves or load it from the game menu.', answer.name, mission.title))
  if (story) { story.target = 'save'; story.save = undefined; story.view = undefined }
  state.saveOverview = undefined
  await refreshSaveProfiles()
  if (state.tab === 'Saves') await import('./saves').then(m => m.refreshSaveSources())
  await refreshStoryPoints()
}

async function goInGame(missionId: string): Promise<void> {
  const mission = missions().find(m => m.id === missionId)
  if (!mission || !story || !linkReady()) return
  if (runningNow(mission)) {
    setNotice(t('The game is already at {0}.', mission.title))
    return
  }
  // Every story step before the target in the game's own order, for the map entries afterwards.
  const at = steps.find(s => s.node === nodeHex(mission.id))
  const before = at
    ? steps.filter(s => s.order < at.order).map(s => s.node)
    : missions().filter(m => !m.optional && m.order < mission.order).map(m => m.id)
  leadPick = leadFor(mission)
  const option = (value: string, label: string) =>
    `<label class="sp-lead"><input type="radio" name="story-lead" value="${value}"${leadPick === value ? ' checked' : ''}> ${label}</label>`
  const body = `<p>${tx('The game jumps its own story to {0}, the way its chapter select would: everything before it is set up and {0} is on offer. It takes a few seconds.', mission.title)}</p>
    <p>${tx('Then you are put at the start of {0} as the character you pick here, and the game saves there.', mission.title)}</p>
    <fieldset class="sp-leads"><legend>${tx('Start as')}</legend>${option('lucia', 'Lucia')}${option('jason', 'Jason')}${option('', tx('Whoever I am now'))}</fieldset>
    <p>${tx('The jump can reset your cash and some mission stats; set them again in the save editor afterwards. Your saves are backed up first, so you can go back.')}</p>`
  if (!await confirmAction(t('Go to {0} in the game', mission.title), body, t('Go there'))) return
  const lead = leadPick
  rememberLead(mission.id, lead)
  let finished = new Set<string>()
  let midMission = false
  // As ViceMenu's story page does it: the game passes the mission before, and its own hand-off (cutscene, lead,
  // place) brings on the target. A jump only brings the story to that mission before.
  const before1 = mainBefore(mission)
  const jumpTo = before1 ?? mission
  story.moved = undefined
  void reportInGame(state.config, 'working', t('Moving the story to {0}', mission.title), t('Backing up your saves'))
  const started = await change(async dataDir => {
    await backupSavesInGame(dataDir)
    finished = new Set(await finishedInGame().catch(() => [] as string[]))
    try {
      return await jumpInGame(jumpTo.id)
    } catch (error) {
      if (!String(error).includes(MISSION_RUNNING)) throw error
      const anyway = `<p>${tx('You are in a mission or cutscene. The game can still jump to {0}, and it saves when it gets there.', mission.title)}</p>
        <p>${tx('The mission you are in may keep going on screen. Load the save the jump writes, from the pause menu, to leave it behind.')}</p>`
      if (!await confirmAction(t('Jump from inside a mission'), anyway, t('Jump anyway'))) return undefined
      midMission = true
      return jumpInGame(jumpTo.id, true)
    }
  }, true)
  if (!started) {
    void reportInGame(state.config, 'failed', '', t('Cancelled'))
    return
  }
  if (!started.ok) {
    void reportInGame(state.config, 'failed', '', started.lines.at(-1) ?? '')
    setNotice(t('The game did not start the move: {0}', started.lines.at(-1) ?? ''), true)
    await checkLink()
    return
  }
  void reportInGame(state.config, 'working', '', t('Jumping to {0}', jumpTo.title))
  story.jumping = { mission: jumpTo.id, title: jumpTo.title, since: Date.now(), armed: before.map(nodeOf), finished, midMission, then: before1 ? { id: mission.id, title: mission.title } : undefined, lead: (lead === 'jason' || lead === 'lucia') && !at?.selfStart ? lead : undefined, start: !!at?.start && !at.selfStart }
  views.renderPane()
  void watchMove()
}

/** Follows a move until the target is up next, nothing has moved for a while, or the game closes. */
async function watchMove(): Promise<void> {
  const move = story?.jumping
  if (!move || !story) return
  const seen = ''
  const changed = Date.now()
  const ticker = setInterval(() => {
    void moveProgress().then(p => {
      if (!story || story.jumping !== move) return
      story.progress = p ?? undefined
      if (state.tab === 'Saves') views.renderPane()
    }, () => undefined)
  }, 1000)
  try {
    await followMove(move, seen, changed)
  } finally {
    clearInterval(ticker)
  }
}

async function followMove(move: NonNullable<StoryState['jumping']>, seen: string, changed: number): Promise<void> {
  const quiet = 5 * 60 * 1000
  const limit = 30 * 60 * 1000
  while (story?.jumping === move) {
    await new Promise(r => setTimeout(r, 3000))
    if (story?.jumping !== move) return
    let link: GameLink | undefined
    try { link = await gameLinkStatus(state.config) } catch { link = undefined }
    if (link) story.link = link
    const now = link?.active.join(' ') ?? ''
    if (now !== seen) { seen = now; changed = Date.now() }
    const there = !!link?.active.includes(nodeHex(move.mission)) && !link.busy
    const gone = !!link && !link.connected
    const stuck = Date.now() - changed > quiet || Date.now() - move.since > limit
    if (there && move.then) {
      // Landed on the mission before: the game now runs every step from it to the target itself, the ones a jump
      // skips (the lead switch, the schedules, the place). Steps that wait on the player are moved on for it.
      const next = move.then
      move.then = undefined
      const from = move.mission
      void reportInGame(state.config, 'working', '', t('At {0}. Taking the game through the steps to {1}.', move.title, next.title))
      if (state.tab === 'Saves') views.renderPane()
      try {
        await driveInGame(state.config, from, next.id)
      } catch (error) {
        story.jumping = undefined
        const why = backendText(String(error))
        void reportInGame(state.config, 'failed', t('Stopped on the way to {0}', next.title), why)
        story.moved = { ok: false, title: next.title, text: why }
        setNotice(t('The story stopped on the way to {0}: {1}', next.title, why), true)
        if (state.tab === 'Saves') views.renderPane()
        return
      }
      move.armed = [...move.armed, nodeOf(from)]
      move.mission = next.id
      move.title = next.title
      changed = Date.now()
      if (state.tab === 'Saves') views.renderPane()
      continue
    }
    if (!there && !gone && !stuck) {
      if (state.tab === 'Saves') views.renderPane()
      continue
    }
    story.jumping = undefined
    if (!gone) {
      await armInGame([]).catch(() => undefined)
      await revealPassed(move.armed, move.finished)
    }
    if (there) {
      const placed: string[] = []
      if (move.lead) {
        const who = move.lead === 'lucia' ? 'Lucia' : 'Jason'
        const lead = move.lead
        void reportInGame(state.config, 'working', '', t('Switching to {0}', who))
        const trySwitch = () => setLeadInGame(lead).then(a => ({ ok: a.ok, error: '' }), e => ({ ok: false, error: String(e) }))
        let switched = await trySwitch()
        if (!switched.ok) {
          // Right after a jump the other lead can still be streaming in.
          await new Promise(r => setTimeout(r, 4000))
          switched = await trySwitch()
        }
        placed.push(switched.ok ? t('You are {0}.', who) : t('Could not switch to {0}: {1}', who, backendText(switched.error)))
        void reportInGame(state.config, 'working', '', placed.at(-1))
        // The game moves the new lead's camera and streaming over a moment; a teleport before that can land short.
        await new Promise(r => setTimeout(r, 2500))
      }
      if (move.start) {
        void reportInGame(state.config, 'working', '', t('Going to the start of {0}', move.title))
        const moved = await goToStartInGame(move.title).then(a => a.ok, () => false)
        if (moved) placed.push(t('You are at the start of {0}.', move.title))
        await new Promise(r => setTimeout(r, 1500))
      }
      void reportInGame(state.config, 'working', '', t('Saving the game'))
      const saved = await saveInGame().then(a => a.ok, () => false)
      story.done = [
        t('The game is at {0}.', move.title),
        ...placed,
        saved ? t('It is saving there now: wait for the save icon in the corner.') : t('Save the game from its pause menu to keep it.'),
        move.midMission ? t('Then load that save to leave the mission you were in.') : '',
        t('Your saves from before the move are under Backups, as "Before a story move".'),
      ].filter(Boolean).join(' ')
      story.moved = { ok: true, title: move.title, text: story.done }
      void reportInGame(state.config, 'done', t('Done: {0}', move.title), saved ? t('Saved. Wait for the save icon.') : t('Save the game from its pause menu to keep it.'))
      setNotice(story.done)
    } else if (gone) {
      story.moved = { ok: false, title: move.title, text: t('The game closed before the move to {0} finished.', move.title) }
      setNotice(story.moved.text, true)
    } else {
      const at = missions().filter(m => link?.active.includes(nodeHex(m.id))).map(m => m.title)
      void reportInGame(state.config, 'failed', t('Stopped on the way to {0}', move.title), at.length ? t('Now at: {0}', at.join(', ')) : '')
      setNotice(at.length
        ? t('The story stopped moving at {0}. Finish or start that part in the game, then try again.', at.join(', '))
        : t('The move to {0} ended, but the game is not showing that mission yet. If you were in a mission or cutscene, finish it, load your save and try again.', move.title), true)
    }
    if (state.tab === 'Saves') views.renderPane()
  }
}

function nodeOf(id: string): string {
  return id.startsWith('m') ? nodeHex(id) : id
}

/** The map and mission entries for the armed steps the game finished during a move. */
async function revealPassed(armed: string[], before: Set<string>): Promise<number> {
  try {
    const now = new Set(await finishedInGame())
    const passed = armed.filter(n => now.has(n) && !before.has(n))
    return passed.length ? await revealInGame(state.config, passed) : 0
  } catch {
    return 0
  }
}

async function switchNow(): Promise<void> {
  if (!linkReady()) return
  const answer = await change(() => switchCharacterInGame(), true)
  if (!answer) return
  setNotice(answer.ok ? t('You are the other character now.') : t('The game did not switch you: {0}', answer.lines.at(-1) ?? ''), !answer.ok)
}

async function goToStart(id: string): Promise<void> {
  if (!id || !linkReady()) return
  const title = stepTitle(nodeOf(id))
  const answer = await change(() => goToStartInGame(steps.find(s => s.node === nodeOf(id))?.title || title), true)
  if (!answer) return
  setNotice(answer.ok ? t('You are at the start of {0}.', title) : t('The game did not move you: {0}', answer.lines.at(-1) ?? ''), !answer.ok)
}

async function passNow(id: string): Promise<void> {
  if (!id || !linkReady()) return
  const mission = { title: stepTitle(nodeOf(id)) }
  const body = `<p>${tx('{0} counts as passed, the way finishing it would, and the story goes on to what comes after it.', mission.title)}</p>
    <p>${tx('Do it from free roam, before the mission starts. Your saves are backed up first.')}</p>`
  if (!await confirmAction(t('Pass {0} in the game', mission.title), body, t('Pass it'))) return
  let running = false
  const answer = await change(async dataDir => {
    await backupSavesInGame(dataDir)
    try {
      return await passInGame(id)
    } catch (error) {
      if (!String(error).includes(MISSION_RUNNING)) throw error
      running = true
      return undefined
    }
  }, true)
  if (running) {
    // A mission on screen can't be handed a result, but the story can jump past it to what comes next.
    const next = missionAfter(nodeOf(id))
    if (next) await goInGame(next.id)
    else setNotice(t('{0} is the last mission: there is nothing after it to jump to.', mission.title), true)
    return
  }
  if (!answer) return
  if (answer.ok) await revealInGame(state.config, [nodeOf(id)]).catch(() => 0)
  setNotice(answer.ok ? t('{0} is passed. The game moves on and saves on its own.', mission.title) : t('The game did not pass it: {0}', answer.lines.at(-1) ?? ''), !answer.ok)
  await checkLink()
}

let leadPick = ''

function leadFor(mission: { id: string; title: string }): string {
  try {
    const kept = localStorage.getItem(`moonshine.storyLead.${mission.id}`)
    if (kept !== null) return kept
  } catch { /* storage unavailable */ }
  return MISSION_LEADS[leadKey(mission.title)] ?? ''
}

function rememberLead(missionId: string, lead: string): void {
  try { localStorage.setItem(`moonshine.storyLead.${missionId}`, lead) } catch { /* storage unavailable */ }
}

/** The main mission just before this one, in the game's own order. */
function mainBefore(mission: { order: number }) {
  return missions().filter(m => !m.optional && m.order < mission.order).sort((a, b) => b.order - a.order)[0]
}

/** The first main mission after a story step, in the game's own order. */
function missionAfter(node: string): StoryMission | undefined {
  const at = steps.find(s => s.node === node)
  if (!at) return undefined
  const main = new Map(missions().filter(m => !m.optional).map(m => [nodeHex(m.id), m]))
  for (const s of steps) if (s.order > at.order && main.has(s.node)) return main.get(s.node)
  return undefined
}

async function saveNow(): Promise<void> {
  if (!linkReady()) return
  const answer = await change(() => saveInGame(), true)
  if (!answer) return
  setNotice(answer.ok ? t('The game is saving: wait for the save icon in the corner.') : t('The game did not save: {0}', answer.lines.at(-1) ?? ''), !answer.ok)
}

async function armNow(id: string): Promise<void> {
  if (!id || !linkReady()) return
  const title = stepTitle(nodeOf(id))
  const answer = await change(() => armInGame([id]), true)
  if (!answer) return
  setNotice(answer.ok ? t('{0} is armed: the game passes it the moment it starts.', title) : t('The game did not arm it: {0}', answer.lines.at(-1) ?? ''), !answer.ok)
}

async function runTool(what: 'status' | 'armed' | 'clear'): Promise<void> {
  if (!linkReady()) return
  const answer = await change(() => storyTool(what), true)
  if (!answer || !story) return
  const title = what === 'status' ? t('Story status') : what === 'armed' ? t('Armed missions') : t('Armed missions cleared')
  story.toolOut = { title, lines: answer.lines }
  if (state.tab === 'Saves') views.renderPane()
}

async function moveStory(missionId: string, skip: boolean): Promise<void> {
  const mission = missions().find(m => m.id === missionId)
  if (!mission) return
  if (!skip && target() === 'new') return newSaveAt(mission)
  const view = story?.view
  const save = story?.saves?.find(s => s.id === story?.save)
  if (!view || !save) return
  const sides = !skip && !!story?.sides
  const order = view.missions.findIndex(m => m.id === mission.id)
  const behind = view.position.done.includes(mission.id)
    || (view.position.upNext.length > 0 && view.position.upNext.every(id => view.missions.findIndex(m => m.id === id) > order))
  const slot = slotName(save)
  const heading = moveHeading(mission, skip)
  const body = `<p>${skip
    ? tx('{0} counts as passed in this save ({1}) and the story moves on to what comes after it.', mission.title, slot)
    : behind
      ? tx('{0} comes before where this save ({1}) is, so the story is played again from a new game up to it. Missions after it are no longer done.', mission.title, slot)
      : tx('The missions between where this save ({1}) is and {0} count as passed, and {0} becomes the next mission.', mission.title, slot)}</p>
    ${sides ? `<p>${tx('Side missions before it are passed too, where the story allows it.')}</p>` : ''}
    <p>${tx('You load in where that part of the story starts.')}</p>
    <p>${tx('Money, weapons and other rewards from passed missions are not added. Your saves are backed up first, so you can undo this from Backups.')}</p>
    <p>${tx('Load the save from the game menu after this.')}</p>`
  if (!await confirmAction(heading, body, t('Apply to save'))) return
  const moved = await change(dataDir => setSaveStory(dataDir, state.config.paths.gameDir, save.id, mission.id, skip, sides))
  if (!moved) return
  const next = moved.position.upNext.map(id => view.missions.find(m => m.id === id)?.title).filter(Boolean)
  const said = next.length
    ? t('{0} is now at {1} ({2}). Up next: {3}.', slot, chapterName(moved.position.chapter), percentText(moved.percent), next.join(', '))
    : t('{0} is now at {1} ({2}).', slot, chapterName(moved.position.chapter), percentText(moved.percent))
  const where = moved.placedAt ? ` ${t('You load in where {0} starts.', moved.placedAt)}` : ''
  setNotice(said + where)
  if (story) { story.chapter = moved.position.chapter; story.pending = undefined; story.done = said + where }
  await import('./save-editor').then(m => m.refreshStorySaves())
  await refreshStoryPoints()
}

/** Whether "New game without the prologue" has something to start from. */
export function noPrologueAvailable(): boolean {
  return (storyReady() && !!chapterStart(2)) || !!afterPrologue()
}

async function switchTo(dataDir: string, name: string, list: SaveProfile[]): Promise<void> {
  const id = list.find(p => p.name === name && !p.active)?.id
  if (id) await switchSaveProfile(dataDir, id)
  markProfileOpened()
  state.saveOverview = undefined
  await refreshSaveProfiles()
  if (state.tab === 'Saves') await import('./saves').then(m => m.refreshSaveSources())
}

export async function runStoryPointAction(name: string, trigger?: HTMLElement): Promise<void> {
  const id = trigger?.dataset.point ?? ''
  const point = points().find(p => p.id === id)
  if (name === 'point-chapter') {
    if (story) story.chapter = Number(trigger?.dataset.chapter)
    views.renderPane()
    document.querySelector<HTMLElement>(`[data-action="point-chapter"][data-chapter="${trigger?.dataset.chapter}"]`)?.focus()
  } else if (name === 'story-target') {
    const value = trigger?.dataset.value
    if (story) { story.target = value === 'new' || value === 'save' ? value : 'game'; story.pending = undefined }
    views.renderPane()
    document.querySelector<HTMLElement>(`[data-action="story-target"][data-value="${target()}"]`)?.focus()
    if (target() === 'game') await checkLink()
  } else if (name === 'story-link-check') {
    await checkLink()
  } else if (name === 'story-link-install') {
    const link = await change(() => installGameLink(state.config))
    if (link && story) {
      story.link = link
      setNotice(t('The game link is ready. Start the game with Play and load a save.'))
    }
  } else if (name === 'story-save-now') {
    await saveNow()
  } else if (name === 'story-switch') {
    await switchNow()
  } else if (name === 'story-go-start') {
    await goToStart(trigger?.dataset.mission ?? '')
  } else if (name === 'story-live-arm') {
    await armNow(trigger?.dataset.mission ?? '')
  } else if (name === 'story-tool') {
    const tool = trigger?.dataset.tool
    if (tool === 'status' || tool === 'armed' || tool === 'clear') await runTool(tool)
  } else if (name === 'story-live-pass') {
    await passNow(trigger?.dataset.mission ?? '')
  } else if (name === 'story-to' || name === 'story-skip') {
    const mission = trigger?.dataset.mission ?? ''
    if (target() === 'game') return goInGame(mission)
    if (target() === 'new') return moveStory(mission, false)
    if (story) { story.pending = { mission, skip: name === 'story-skip' }; story.done = undefined }
    views.renderPane()
    document.getElementById('story-apply')?.focus()
  } else if (name === 'story-apply') {
    const pick = story?.pending
    if (pick) await moveStory(pick.mission, pick.skip)
  } else if (name === 'story-cancel') {
    if (story) story.pending = undefined
    views.renderPane()
  } else if (name === 'point-import-folder' || name === 'point-import-zip') {
    const zip = name === 'point-import-zip'
    const chosen = await open(zip
      ? { title: t('Choose a save pack'), multiple: false, directory: false, filters: [{ name: t('Save pack'), extensions: ['zip', 'rar', '7z'] }] }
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
      await switchTo(dataDir, answer.name, await createSaveProfile(dataDir, answer.name, false))
      setNotice(t('{0} is now your active profile. Start the game for a fresh story.', answer.name))
    })
    await refreshStoryPoints()
  } else if (name === 'point-skip-prologue') {
    const first = chapterStart(2)
    if (first && linkReady()) {
      await goInGame(first.id)
      return
    }
    // A save the game itself wrote after the prologue starts there for real; one made from nothing only has the
    // story position, and the game plays the prologue again from it.
    const kept = afterPrologue()
    const start = kept || !storyReady() ? undefined : chapterStart(2)
    if (kept) await runStoryPointAction('point-start', Object.assign(document.createElement('button'), { dataset: { point: kept.id } }))
    else if (start) await newSaveAt(start, t('New game, no prologue'))
  } else if (name === 'point-start' && point) {
    const answer = await askProfileName(t('New profile from {0}', bareTitle(point.title)), bareTitle(point.title), t('Create'), false)
    if (!answer) return
    await change(async dataDir => {
      await switchTo(dataDir, answer.name, await startProfileFromPoint(dataDir, point.id, answer.name))
      setNotice(t('{0} is now your active profile. Load the save from the game menu.', answer.name))
    })
    await refreshStoryPoints()
  } else if (name === 'point-remove' && point) {
    if (!await confirmAction(t('Forget {0}', bareTitle(point.title)), `<p>${tx('Only this copy is removed. Your saves and profiles stay as they are.')}</p>`, t('Forget'), t('Cancel'), true)) return
    await change(dataDir => removeStoryPoint(dataDir, point.id))
    await refreshStoryPoints()
  }
}

document.addEventListener('change', event => {
  const input = event.target
  if (input instanceof HTMLInputElement && input.name === 'story-lead') {
    leadPick = input.value
    return
  }
  if (input instanceof HTMLInputElement && input.hasAttribute('data-story-sides') && story) {
    story.sides = input.checked
    return
  }
  if (!(input instanceof HTMLSelectElement) || input.id !== 'story-save-select' || !story) return
  story.save = input.value
  story.pending = undefined
  story.done = undefined
  story.view = undefined
  story.viewError = undefined
  views.renderPane()
  const mine = ++request
  void readView(story.dataDir, input.value, mine).then(() => { if (state.tab === 'Saves') views.renderPane() })
})
