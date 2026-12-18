import { open } from '@tauri-apps/plugin-dialog'
import {
  applySaveEdits, copySaveToSlot, deleteStorySave, fetchSaveKey, findSaveValues, forgetSaveKey, listSaveSections, listStorySaves,
  loadSaveKey, planSaveEdits, readStorySave, saveEditorCatalog, saveEditorStatus, setSaveValues,
  type AppliedEdits, type CatalogItem, type EditorStatus, type EditStep, type SaveSection, type SaveSummary,
  type SaveValue, type StorySave, type ValueEdit, type ValuePage,
} from '../api/save-editor'
import { backendText } from '../backend-text'
import { confirmAction } from '../confirm'
import { icons } from '../controls'
import { setNotice } from '../feedback'
import { getLanguage, t } from '../i18n'
import { el, isBusyProcess, tx } from '../render'
import { state } from '../state'
import { esc } from '../ui'
import { views } from '../views'
import { freshRows, pickAll, pickRow, renderRows, stepsFor, type RowCategory, type RowsState } from './save-editor-rows'
import { openedProfile } from './save-profiles'
import { pickStorySave, refreshStoryPoints, slotName } from './story-points'
import { saveDate } from './saves/confirm'
import { group, openGroup } from './saves/group'
import './save-editor.css'

type EditorSection =
  | 'quick' | 'money' | 'characters' | 'relationship' | 'weapons' | 'wardrobe'
  | 'garage' | 'map' | 'completion' | 'trophies' | 'stats' | 'story' | 'values' | 'rows'

type StorySort = 'newest' | 'progress' | 'slot'

const EDITOR_SECTIONS: { key: EditorSection; label: string }[] = [
  { key: 'quick', label: 'Quick unlocks' },
  { key: 'rows', label: 'Everything' },
  { key: 'money', label: 'Money' },
  { key: 'characters', label: 'Lucia & Jason' },
  { key: 'relationship', label: 'Relationship' },
  { key: 'weapons', label: 'Weapons & ammo' },
  { key: 'wardrobe', label: 'Wardrobe' },
  { key: 'garage', label: 'Cars & properties' },
  { key: 'map', label: 'Map & world' },
  { key: 'completion', label: '100% & collectibles' },
  { key: 'trophies', label: 'Trophies & cheats' },
  { key: 'stats', label: 'Stats' },
  { key: 'story', label: 'Story progress' },
  { key: 'values', label: 'All values' },
]

const QUICK_ACTIONS: { key: string; label: string; help: string }[] = [
  { key: 'money', label: 'Money', help: 'Cash, stash and bank to the most the game allows.' },
  { key: 'ammo', label: 'Ammo & pocket items', help: 'Every ammo type full, missing types added, pocket items topped up.' },
  { key: 'characters', label: 'Character stats', help: 'Skills 99, special meter, health, stamina and focus bars full, top strength, cardio and focus levels, full health and armour.' },
  { key: 'weapons', label: 'Weapons', help: 'Every regular weapon for both, in the weapon locker and ready to equip, and owned weapon variants made usable.' },
  { key: 'clothes', label: 'Clothes & outfits', help: 'Every outfit piece for Lucia and Jason, and every saved outfit slot.' },
  { key: 'map', label: 'Map & radio', help: 'The whole map revealed, every radio station and track, the news marked read.' },
  { key: 'completion', label: '100% completion', help: 'Collectibles, challenges, gyms, hoops, robberies, activities, discoveries, compendium and stunts.' },
  { key: 'trophies', label: 'Awards & cheats', help: 'Every profile award and every cheat code unlocked.' },
  { key: 'relationship', label: 'Relationship lock', help: 'Lucia and Jason at the top of the relationship meter, locked so it cannot drop.' },
]

const STORY_SORTS: { value: StorySort; label: string }[] = [
  { value: 'newest', label: 'Newest' },
  { value: 'progress', label: 'Progress' },
  { value: 'slot', label: 'Slot' },
]

function ownerName(owner: number): string {
  return owner === 1 ? 'Lucia' : owner === 2 ? 'Jason' : t('Both')
}
const WHO_NAMES: Record<string, string> = { lucia: 'Lucia', jason: 'Jason' }

type EditorState = {
  dataDir: string
  status?: EditorStatus
  statusError?: string
  saves?: StorySave[]
  savesError?: string
  search: string
  sort: StorySort
  copyTarget: Record<string, string>
  openId?: string
  summary?: SaveSummary
  summaryError?: string
  plan?: EditStep[]
  heldBack?: Record<string, number>
  section: EditorSection
  pending: Map<string, EditStep>
  quick: Set<string>
  keepStory: boolean
  cheatsEarly: boolean
  catalog?: CatalogItem[]
  catalogError?: string
  wardrobeSearch: string
  wardrobeWho: string
  garageSearch: string
  statsCategory: string
  lastResult?: AppliedEdits
  busy?: string
  values: ValuesState
  rows: RowsState
}

type ValuesState = {
  sections?: SaveSection[]
  error?: string
  section: string
  query: string
  page?: ValuePage
  loading: boolean
  edits: Map<string, ValueEdit & { old: string; label: string }>
}

const freshValues = (): ValuesState => ({ section: 'all', query: '', loading: false, edits: new Map() })

let editor: EditorState | undefined
let editorRequest = 0

function editorFor(dataDir: string): EditorState {
  if (editor?.dataDir !== dataDir) {
    editor = {
      dataDir, search: '', sort: 'newest', copyTarget: {}, section: 'quick', pending: new Map(),
      quick: new Set(QUICK_ACTIONS.map(a => a.key)), keepStory: true, cheatsEarly: false,
      wardrobeSearch: '', wardrobeWho: 'lucia', garageSearch: '', statsCategory: 'progress', values: freshValues(), rows: freshRows(),
    }
  }
  return editor
}

function redrawEditor(): void {
  if (state.tab === 'Saves') views.renderPane()
}

function editorBlocked(): boolean {
  return !!editor?.busy || !!state.setupBusy || state.updateInstalling || state.runtimeBusy || isBusyProcess()
}

export function storySavesOpen(): boolean {
  return !!editor?.openId && editor.dataDir === state.config.paths.dataDir
}

/** The game writes saves while it runs: once it closes, the list and the open save are read again from disk,
 *  so nothing on screen is older than the files. Changes not applied yet stay queued; they are applied to the
 *  save as it is now. */
export async function gameClosed(): Promise<void> {
  const ed = editor
  if (!ed || ed.dataDir !== state.config.paths.dataDir) return
  await refreshStorySaves()
  if (!ed.openId) return
  if (!ed.saves?.some(s => s.id === ed.openId)) {
    ed.openId = undefined
    ed.summary = undefined
    clearPending(ed)
    redrawEditor()
    return
  }
  ed.values = freshValues()
  ed.rows = freshRows()
  await reloadSummary()
}

export async function refreshStorySaves(): Promise<void> {
  const dataDir = state.config.paths.dataDir
  if (!dataDir) return
  const ed = editorFor(dataDir)
  const mine = ++editorRequest
  const [status, saves] = await Promise.allSettled([saveEditorStatus(dataDir), listStorySaves(dataDir)])
  if (mine !== editorRequest || editor !== ed) return
  if (status.status === 'fulfilled') { ed.status = status.value; ed.statusError = undefined } else ed.statusError = String(status.reason)
  if (saves.status === 'fulfilled') { ed.saves = saves.value; ed.savesError = undefined } else ed.savesError = String(saves.reason)
  redrawEditor()
}

// --- formatting -------------------------------------------------------------

function storyNumber(value: number, digits = 0): string {
  return value.toLocaleString(getLanguage(), { maximumFractionDigits: digits })
}

function storyMoney(value: number): string {
  return '$' + storyNumber(value)
}

function storyPercent(value: number | null | undefined): string {
  return value == null ? '—' : t('{0}%', storyNumber(value, 2))
}

function partProblem(part: unknown): string | null {
  if (part && typeof part === 'object' && 'problem' in part && 'detail' in part) {
    return String((part as { detail: unknown }).detail ?? (part as { problem: unknown }).problem)
  }
  return null
}

function problemNote(part: unknown): string {
  const problem = partProblem(part)
  return problem ? `<p class="se-note warn">${tx('This part of the save could not be read: {0}', problem)}</p>` : ''
}

function stepLabel(label: string): string {
  switch (label) {
    case 'Money to the most the game allows': return t('Money to the most the game allows')
    case 'Fill every ammo type carried': return t('Fill every ammo type carried')
    case 'Add missing ammo types': return t('Add missing ammo types')
    case 'Fill pocket items': return t('Fill pocket items')
    case 'Health, stamina and focus bars to full': return t('Health, stamina and focus bars to full')
    case 'Strength, cardio and focus levels to the top': return t('Strength, cardio and focus levels to the top')
    case 'Skills to 99 and special meter full': return t('Skills to 99 and special meter full')
    case 'Health to full': return t('Health to full')
    case 'Armour to full': return t('Armour to full')
    case 'Every weapon for both characters': return t('Every weapon for both characters')
    case 'Make owned weapon variants usable': return t('Make owned weapon variants usable')
    case 'Every outfit piece for Lucia': return t('Every outfit piece for Lucia')
    case 'Every outfit piece for Jason': return t('Every outfit piece for Jason')
    case 'Saved outfits for both': return t('Saved outfits for both')
    case 'Reveal the whole map': return t('Reveal the whole map')
    case 'Unlock every radio station and track': return t('Unlock every radio station and track')
    case 'Mark the news read': return t('Mark the news read')
    case 'Collectibles': return t('Collectibles')
    case 'Challenges': return t('Challenges')
    case 'Gym memberships': return t('Gym memberships')
    case 'Basketball hoops': return t('Basketball hoops')
    case 'Robberies': return t('Robberies')
    case 'Fencing': return t('Fencing')
    case 'Activities': return t('Activities')
    case 'Places discovered': return t('Places discovered')
    case 'Compendium': return t('Compendium')
    case 'Vehicles studied': return t('Vehicles studied')
    case 'Gang operations': return t('Gang operations')
    case 'Optional tasks': return t('Optional tasks')
    case 'Shooting range rewards': return t('Shooting range rewards')
    case 'Stunt jumps, base jumps and flights': return t('Stunt jumps, base jumps and flights')
    case 'Every profile award': return t('Every profile award')
    case 'Every cheat': return t('Every cheat')
    case 'Relationship to the top and locked there': return t('Relationship to the top and locked there')
    default: return label
  }
}

function errorText(code: string): string {
  switch (code) {
    case 'not_offered': return t('That item is not offered for this character.')
    case 'stale_item': return t('The save changed since it was read. Open it again and retry.')
    case 'protected_stat': return t('That stat is protected because the game checks it.')
    case 'relationship_locked': return t('The relationship is locked. Unlock it first.')
    case 'out_of_range': return t('That value is outside what the game allows.')
    case 'verify_failed': return t('The change did not read back as written, so it was left out.')
    case 'layout_changed': return t('This save stores that part differently, so it was left alone.')
    case 'parking_only':
    case 'no_free_spot': return t('There is no free garage spot. Buy a garage first.')
    case 'read_only': return t('The game does not allow this change on that car.')
    case 'no_free_outfit_slot': return t('Every outfit slot is taken. Clear one first.')
    case 'mission_scans': return t('The game only allows this once the story is finished.')
    case 'kenton_missions': return t("Play Kenton's missions Rivals and Maritime Disputes first.")
    case 'range_not_gold': return t('Every shooting range course needs gold first.')
    case 'vehicle_limit': return t('The garage list is full: the game keeps at most 40 vehicles.')
    case 'item_limit': return t('The inventory is full. Remove something first.')
    case 'bad_spot': return t('That car can only go in an indoor spot of a garage you already own.')
    case 'model_held_back': return t('That vehicle is held back because it breaks saves.')
    case 'standout_character': return t('This save has no character in the world, so standout weapons can\'t be added to it.')
    case 'no_vest': return t('Add body armour under Tools first.')
    default: return code
  }
}

// --- the story save list -----------------------------------------------------

function sortedSaves(ed: EditorState): StorySave[] {
  const query = ed.search.trim().toLowerCase()
  const list = (ed.saves ?? []).filter(s => !query || s.title.toLowerCase().includes(query) || s.slot.toLowerCase().includes(query))
  const by: Record<StorySort, (a: StorySave, b: StorySave) => number> = {
    newest: (a, b) => b.savedAt - a.savedAt,
    progress: (a, b) => (b.percent ?? -1) - (a.percent ?? -1),
    slot: (a, b) => a.slot.localeCompare(b.slot),
  }
  return list.sort(by[ed.sort])
}

function storyCard(save: StorySave, ed: EditorState, disabled: string): string {
  const pct = save.percent ?? 0
  const target = ed.copyTarget[save.id] ?? ''
  const taken = new Set((ed.saves ?? []).map(s => s.slot))
  const slots = Array.from({ length: 15 }, (_, i) => `SARC${String(i).padStart(4, '0')}`)
    .filter(slot => slot !== save.slot)
    .map(slot => `<option value="${slot}"${slot === target ? ' selected' : ''}>${esc(t('Slot {0}', Number(slot.slice(4)) + 1))}${taken.has(slot) ? ' · ' + esc(t('replaces a save')) : ''}</option>`)
    .join('')
  return `<article class="se-save" data-se-save="${esc(save.id)}">
    <div class="se-save-head">
      <span class="se-slot${save.autosave ? ' auto' : ''}">${esc(slotName(save))}</span>
      <span class="se-date">${esc(saveDate(save.savedAt))}</span>
    </div>
    <h3 class="se-save-title"><bdi>${esc(save.title.replace(/^\(Autosave\)\s*/, ''))}</bdi></h3>
    <div class="se-progress" role="img" aria-label="${esc(t('Story progress {0}', storyPercent(save.percent)))}">
      <span style="inline-size:${Math.max(0, Math.min(100, pct))}%"></span>
    </div>
    <p class="se-save-meta">${tx('Story progress {0}', storyPercent(save.percent))}</p>
    <div class="se-save-actions">
      <button type="button" class="btn sm primary" data-se="open" data-id="${esc(save.id)}"${disabled}>${icons.settings}<span>${tx('Edit this save')}</span></button>
      <label class="se-copy">
        <select data-se-copy-target="${esc(save.id)}" aria-label="${tx('Copy to slot')}"${disabled}>
          <option value="">${tx('Copy to another slot…')}</option>${slots}
        </select>
      </label>
      <button type="button" class="btn sm" data-se="copy" data-id="${esc(save.id)}"${target ? disabled : ' disabled'}>${icons.copy}<span>${tx('Copy')}</span></button>
      <button type="button" class="btn sm danger" data-se="delete" data-id="${esc(save.id)}"${disabled}>${tx('Delete save')}</button>
    </div>
  </article>`
}

/** Every slot of the open profile, so it is plain which ones hold a save. */
function slotMap(ed: EditorState): string {
  const bySlot = new Map((ed.saves ?? []).map(s => [s.slot, s]))
  const cells = Array.from({ length: 15 }, (_, i) => {
    const save = bySlot.get(`SARC${String(i).padStart(4, '0')}`)
    const name = t('Slot {0}', i + 1)
    if (!save) return `<li class="se-slotmap-cell" title="${esc(`${name}: ${t('Empty')}`)}"><b>${i + 1}</b><small>${tx('Empty')}</small></li>`
    const title = save.title.replace(/^\(Autosave\)\s*/, '')
    return `<li class="se-slotmap-cell filled${save.autosave ? ' auto' : ''}" title="${esc(`${name}: ${title} · ${storyPercent(save.percent)}`)}">
      <b>${i + 1}</b><small>${save.autosave ? tx('Autosave') : esc(storyPercent(save.percent))}</small></li>`
  }).join('')
  return `<div class="se-slotmap-wrap">
    <p class="runtime-detail">${tx('A profile has 15 save slots, the same ones the game shows under Load Game. Filled slots are listed below with their story progress.')}</p>
    <ol class="se-slotmap" aria-label="${tx('Save slots in this profile')}">${cells}</ol>
  </div>`
}

/** Slot counts, the story picker and kept saves all follow the saves folder. */
async function afterSlotChange(): Promise<void> {
  state.saveOverview = undefined
  await import('./saves').then(m => m.refreshSaveSources())
  await refreshStoryPoints()
}

function keyCard(ed: EditorState, disabled: string): string {
  const status = ed.status
  if (status?.keyReady) return ''
  return `<div class="se-key">
    <h3>${tx('Unlock save editing')}</h3>
    <p>${tx('Story saves are encrypted. To read and change them, Moonshine needs the save key that the community published.')}</p>
    <p>${tx('Download it once from GitHub: Moonshine fetches that one file, checks its fingerprint, and keeps only the key in your data folder. Nothing about you or your saves is sent. You can also load the file yourself.')}</p>
    <p class="se-note"><bdi dir="ltr" class="save-path">${esc(status?.keySource ?? '')}</bdi></p>
    <div class="se-row-actions">
      <button type="button" class="btn sm primary" data-se="fetch-key"${disabled}>${icons.download}<span>${tx('Download the save key')}</span></button>
      <button type="button" class="btn sm" data-se="load-key"${disabled}>${icons.folder}<span>${tx('Load key file…')}</span></button>
    </div>
  </div>`
}

export function renderStorySavesSection(): string {
  const dataDir = state.config.paths.dataDir
  if (!dataDir) return ''
  const ed = editorFor(dataDir)
  const disabled = editorBlocked() ? ' disabled' : ''
  const engineDown = ed.status && !ed.status.engine
  const list = sortedSaves(ed)
  const sortButtons = STORY_SORTS
    .map(({ value, label }) => `<button type="button" class="seg-btn" role="radio" aria-checked="${ed.sort === value}" data-se="sort" data-value="${value}">${tx(label)}</button>`)
    .join('')
  return group('story-saves', tx('Story saves'), tx('Edit, copy or delete the saves in this profile.'), `<div class="se-saves">
    <p class="runtime-detail">${tx('Edit this save opens the editor: money, stats, weapons, clothes, cars, the map, 100% completion and the story. Copy puts a duplicate in another slot. Delete save removes it from this profile. Every change backs up your saves first.')}</p>
    ${ed.statusError ? `<p class="se-note warn">${esc(backendText(ed.statusError))}</p>` : ''}
    ${engineDown ? `<p class="se-note warn" role="alert">${esc(backendText(ed.status?.engineError ?? ''))}</p>` : ''}
    ${keyCard(ed, disabled)}
    ${ed.status?.keyReady && ed.saves?.length ? `<div class="se-toolbar">
      <label class="se-search">${icons.search}<input type="search" data-se-input="search" value="${esc(ed.search)}" placeholder="${tx('Search saves')}" aria-label="${tx('Search saves')}"></label>
      <div class="segmented" role="radiogroup" aria-label="${tx('Sort saves')}">${sortButtons}</div>
    </div>` : ''}
    ${ed.savesError ? `<p class="se-note warn">${esc(backendText(ed.savesError))}</p>`
      : !ed.saves ? `<p class="save-empty">${tx('Looking for story saves…')}</p>`
      : !ed.saves.length ? `<p class="save-empty">${tx('No story saves yet. Play until the game saves, then come back.')}</p>`
      : `${slotMap(ed)}<div class="se-save-grid">${list.map(save => storyCard(save, ed, ed.status?.keyReady ? disabled : ' disabled')).join('')}</div>`}
    ${ed.status?.keyReady ? `<p class="se-credit">${tx('The save key is stored in your data folder.')} <button type="button" class="link-btn danger" data-se="forget-key"${disabled}>${tx('Remove the save key')}</button></p>` : ''}
  </div>`, { headingId: 'story-saves-heading', tag: ed.saves?.length ? String(ed.saves.length) : undefined })
}

// --- the editor ---------------------------------------------------------------

function pendingButton(key: string, label: string, step: EditStep, disabled = ''): string {
  const queued = editor?.pending.has(key)
  return `<button type="button" class="btn sm${queued ? ' queued' : ''}" data-se="toggle-step" data-key="${esc(key)}"
    data-step="${esc(JSON.stringify(step))}" aria-pressed="${queued ? 'true' : 'false'}"${disabled}>
    ${queued ? icons.check : ''}<span>${esc(label)}</span></button>`
}

function planButtons(ed: EditorState, action: string): string {
  const steps = (ed.plan ?? []).filter(s => s.action === action)
  if (!steps.length) return ''
  return `<div class="se-row-actions">${steps.map(s => pendingButton('plan:' + s.label, stepLabel(s.label), s)).join('')}</div>`
}

function numberField(key: string, label: string, value: number, min: number, max: number, step: EditStep | null, hint = '', decimals = false): string {
  return `<label class="se-field">
    <span class="se-field-label">${esc(label)}</span>
    <span class="se-field-input">
      <input type="number" inputmode="${decimals ? 'decimal' : 'numeric'}" min="${min}" max="${max}" step="${decimals ? 'any' : '1'}" value="${esc(value)}" data-se-number="${esc(key)}"
        data-min="${min}" data-max="${max}"${decimals ? ' data-decimals="1"' : ''}${step ? ` data-template="${esc(JSON.stringify(step))}"` : ''}>
      <button type="button" class="btn sm ghost" data-se="max" data-key="${esc(key)}">${tx('Max')}</button>
    </span>
    ${hint ? `<span class="se-field-hint">${esc(hint)}</span>` : ''}
  </label>`
}

function sectionMoney(s: SaveSummary): string {
  const rows: any[] = Array.isArray(s.money) ? s.money : []
  const kinds: Record<string, string> = { cash: t('Cash'), stash: t('Stash'), bank: t('Bank'), savings: t('Savings') }
  return `<p class="se-lead">${tx('Set each balance by hand, or raise them all to the most the game allows. Values above the limit are what the game itself refuses to keep.')}</p>
    ${problemNote(s.money)}
    ${planButtons(editor!, 'money')}
    <div class="se-fields">${rows.filter(r => r.max != null).map(r => numberField(
      `money:${r.inv}:${r.idx}`,
      `${t(WHO_NAMES[r.who] ?? r.who)} · ${kinds[r.kind] ?? r.kind}`,
      r.value, 0, r.max,
      { label: t('{0} {1} to {2}', t(WHO_NAMES[r.who] ?? r.who), kinds[r.kind] ?? r.kind, '{value}'), edits: { money: [{ inv: r.inv, idx: r.idx, value: r.value, newValue: '{value}' }] } },
      t('Now {0}, up to {1}', storyMoney(r.value), storyMoney(r.max)),
    )).join('') || `<p class="save-empty">${tx('This save has no money rows the editor can change.')}</p>`}</div>`
}

function sectionCharacters(s: SaveSummary): string {
  const player = s.player ?? {}
  const levels = s.levels ?? {}
  const growth = s.growth ?? {}
  const world = s.world ?? {}
  const profiles: any[] = player.profiles ?? []
  const people: any[] = player.characters ?? []
  const blocks = people.map(c => {
    const who: string = c.key
    const name = t(WHO_NAMES[who] ?? c.name)
    const lv = (levels.characters ?? []).find((x: any) => x.key === who)?.levels ?? {}
    const maxes = levels.charMax?.[who] ?? {}
    const caps = (growth.characters ?? []).find((x: any) => x.key === who)?.capacities ?? {}
    const profileOptions = profiles.map(p => `<option value="${esc(p.key)}"${p.key === c.profileTier ? ' selected' : ''}>${esc(p.name)}</option>`).join('')
    return `<div class="se-card">
      <h3>${esc(name)}</h3>
      <div class="se-row-actions">
        ${pendingButton(`meter:${who}`, t('Fill the special meter'), { label: t('{0}: special meter full', name), edits: { world: { [who]: { meter: 'full' } } } })}
      </div>
      <div class="se-fields">
        ${numberField(`skills:${who}`, t('Skills'), Math.min(...(c.skills ?? [player.skillMin ?? 1])), player.skillMin ?? 1, player.skillMax ?? 99,
          { label: t('{0}: skills to {1}', name, '{value}'), edits: { world: { [who]: { skills: '{value}' } } } },
          t('Every skill is raised to this value. Skills are never lowered.'))}
        ${(['muscle', 'cardio', 'focus'] as const).filter(k => lv[k]).map(k => numberField(`level:${who}:${k}`,
          k === 'muscle' ? t('Strength level') : k === 'cardio' ? t('Cardio level') : t('Focus level'),
          lv[k].value, 0, maxes[k] ?? lv[k].max,
          { label: t('{0}: {1} to {2}', name, k === 'muscle' ? t('Strength level') : k === 'cardio' ? t('Cardio level') : t('Focus level'), '{value}'), edits: { world: { levels: { [who]: { [k]: '{value}' } } } } })).join('')}
        ${Object.entries(caps).map(([k, v]: [string, any]) => numberField(`cap:${who}:${k}`, v.label, v.value, 0, v.max ?? 100,
          { label: t('{0}: {1} to {2}', name, v.label, '{value}'), edits: { world: { growth: { [who]: { [k]: '{value}' } } } } })).join('')}
      </div>
      ${profiles.length ? `<label class="se-field">
        <span class="se-field-label">${tx('Criminal profile')}</span>
        <select data-se-select="profile:${esc(who)}" data-who="${esc(who)}">${profileOptions}</select>
        <span class="se-field-hint">${tx('How the game rates your crimes. It changes how people and police react.')}</span>
      </label>` : ''}
    </div>`
  })
  return `<p class="se-lead">${tx('Skills, the special meter, body levels and health capacity for each character. Health and armour are shared by whoever you play.')}</p>
    ${problemNote(player)}${problemNote(levels)}${problemNote(growth)}
    ${planButtons(editor!, 'characters')}
    <div class="se-cards">${blocks.join('')}</div>
    <div class="se-card">
      <h3>${tx('Health & armour')}</h3>
      <div class="se-fields">
        ${world.healthMax ? numberField('health', t('Health'), world.health ?? 0, 1, world.healthMax,
          { label: t('Health to {0}', '{value}'), edits: { world: { health: '{value}' } } }) : ''}
      </div>
      <div class="se-row-actions">${pendingButton('armour', t('Fill armour'), { label: t('Armour to full'), edits: { world: { armour: 'full' } } })}</div>
    </div>`
}

function sectionRelationship(s: SaveSummary): string {
  const rel = s.player?.relationship
  if (!rel || partProblem(s.player)) return problemNote(s.player) || `<p class="save-empty">${tx('This save has no relationship meter yet.')}</p>`
  return `<p class="se-lead">${tx('How close Lucia and Jason are. Locking keeps it at the top so nothing in the story can lower it; unlock it any time.')}</p>
    <div class="se-card">
      <dl class="se-facts">
        <div><dt>${tx('Now')}</dt><dd>${esc(storyNumber(rel.value))} / ${esc(storyNumber(rel.cap))}</dd></div>
        <div><dt>${tx('Level')}</dt><dd>${esc(rel.level)}</dd></div>
        <div><dt>${tx('Locked')}</dt><dd>${rel.locked ? tx('Yes') : tx('No')}</dd></div>
      </dl>
      <div class="se-fields">${numberField('relationship', t('Relationship'), rel.value, rel.lowerCap ?? 0, rel.cap,
        { label: t('Relationship to {0}', '{value}'), edits: { world: { relationship: '{value}' } } },
        rel.locked ? t('Unlock it before setting a value.') : t('The story raises the cap as you play.'))}</div>
      <div class="se-row-actions">
        ${pendingButton('rel-lock', t('Max and lock'), { label: t('Relationship to the top and locked there'), edits: { relationshipLock: true } })}
        ${rel.locked ? pendingButton('rel-unlock', t('Unlock'), { label: t('Relationship unlocked'), edits: { relationshipLock: false } }) : ''}
      </div>
    </div>`
}

type GunGroup = 'offered' | 'legendary' | 'experimental' | 'standout'

function gunEdits(who: string, group: GunGroup, ids: string[]): Record<string, unknown> {
  if (group === 'offered') return { guns: { [who]: ids } }
  if (group === 'standout') return { guns: { standout: ids } }
  return { guns: { [group]: { [who]: ids } } }
}

function gunPicks(step: EditStep | undefined, who: string, group: GunGroup): string[] {
  const guns = (step?.edits.guns ?? {}) as Record<string, any>
  if (group === 'offered') return guns[who] ?? []
  if (group === 'standout') return guns.standout ?? []
  return guns[group]?.[who] ?? []
}

function gunList(who: string, group: GunGroup, guns: any[], title: string, note = ''): string {
  if (!guns.length) return ''
  const chosen = new Set(gunPicks(editor?.pending.get(`guns:${who}:${group}`), who, group))
  return `<details class="se-group">
    <summary>${esc(title)} <span class="runtime-tag">${guns.length}</span></summary>
    ${note ? `<p class="se-note">${esc(note)}</p>` : ''}
    <div class="se-row-actions"><button type="button" class="btn sm" data-se="guns-all" data-who="${esc(who)}" data-group="${group}">${tx('Select all')}</button></div>
    <div class="se-checks">${guns.map(g => `<label class="se-check"><input type="checkbox" data-se-gun="${esc(g.id)}" data-who="${esc(who)}" data-group="${group}"${chosen.has(g.id) ? ' checked' : ''}>
      <span>${esc(g.label)}</span><small>${esc(g.gunLabel && g.gunLabel !== g.label ? g.gunLabel : g.kind || g.type || '')}</small></label>`).join('')}</div>
  </details>`
}

function sectionWeapons(s: SaveSummary): string {
  const guns = s.guns ?? {}
  const ammo: any[] = Array.isArray(s.ammo) ? s.ammo : []
  const people: any[] = guns.characters ?? []
  const standout: any[] = guns.standout ?? []
  return `<p class="se-lead">${tx('Give weapons to either character and fill their ammo. Weapons a mission hands you later are held back so the story still works.')}</p>
    ${problemNote(guns)}
    ${planButtons(editor!, 'weapons')}
    ${people.map(c => {
      const name = t(WHO_NAMES[c.who] ?? c.who)
      return `<div class="se-card">
      <h3>${esc(name)} <span class="runtime-tag">${tx('{0} owned', (c.owned ?? []).length)}</span></h3>
      ${c.problem ? `<p class="se-note warn">${esc(c.problem)}</p>` : ''}
      <div class="se-row-actions">${pendingButton(`finishes:${c.who}`, t('Every finish for owned weapons'),
        { label: t('{0}: every finish for owned weapons', name), edits: { guns: { variants: { [c.who]: 'all' } } } })}</div>
      ${gunList(c.who, 'offered', c.offered ?? [], t('Regular weapons'))}
      ${gunList(c.who, 'legendary', c.legendary ?? [], t('Special editions'), t('Reward and ex-con finishes, added with their gun.'))}
      ${gunList(c.who, 'experimental', c.experimental ?? [], t('Other variants'), t('Variants the game rarely hands out.'))}
    </div>`
    }).join('')}
    ${standout.length ? `<div class="se-card"><h3>${tx('Standout weapons')}</h3>
      ${gunList('both', 'standout', standout, t('Standout weapons'), t('Named weapons with a unique look, given to both characters the way picking one up does.'))}</div>` : ''}
    <div class="se-card">
      <h3>${tx('Ammo')}</h3>
      ${planButtons(editor!, 'ammo')}
      <div class="se-fields">${ammo.map(a => numberField(`ammo:${a.inv}:${a.idx}`, `${t(WHO_NAMES[a.who] ?? a.who)} · ${a.label}`, a.value, 0, a.max,
        { label: t('{0} {1} to {2}', t(WHO_NAMES[a.who] ?? a.who), a.label, '{value}'), edits: { ammo: [{ inv: a.inv, idx: a.idx, value: a.value, newValue: '{value}' }] } })).join('')}</div>
    </div>`
}

function sectionWardrobe(s: SaveSummary, ed: EditorState): string {
  const wardrobe = s.wardrobe ?? {}
  const counts = wardrobe.clothing ?? {}
  const queued = ed.pending.get('wardrobe')?.edits.items as { add: { owner: string; item: string }[] } | undefined
  const chosen = new Set((queued?.add ?? []).map(x => x.owner + ':' + x.item))
  let results = ''
  if (ed.catalog) {
    const query = ed.wardrobeSearch.trim().toLowerCase()
    const items = ed.catalog.filter(i => i.kind === 'clothing' && i.who.includes(ed.wardrobeWho) && (!query || i.name.toLowerCase().includes(query) || i.cat.includes(query)))
    const shown = items.slice(0, 80)
    results = `<p class="se-note">${tx('{0} pieces match. Showing {1}.', items.length, shown.length)}</p>
      <div class="se-checks">${shown.map(i => `<label class="se-check"><input type="checkbox" data-se-item="${esc(i.id)}" data-who="${esc(ed.wardrobeWho)}"${chosen.has(ed.wardrobeWho + ':' + i.id) ? ' checked' : ''}>
        <span>${esc(i.name)}</span><small>${esc(i.cat)}${i.story ? ' · ' + esc(t('story reward')) : ''}</small></label>`).join('')}</div>`
  } else if (ed.catalogError) {
    results = `<p class="se-note warn">${esc(backendText(ed.catalogError))}</p>`
  } else {
    results = `<button type="button" class="btn sm" data-se="load-catalog">${icons.search}<span>${tx('Browse every piece')}</span></button>`
  }
  const whoButtons = Object.entries(WHO_NAMES).map(([key, name]) =>
    `<button type="button" class="seg-btn" role="radio" aria-checked="${ed.wardrobeWho === key}" data-se="wardrobe-who" data-value="${key}">${esc(t(name))}</button>`).join('')
  return `<p class="se-lead">${tx('Add clothes to each wardrobe, one piece at a time or all at once. Story outfits stay held back until their mission unless you turn that off in Quick unlocks.')}</p>
    ${problemNote(wardrobe)}
    <dl class="se-facts">${Object.entries(counts).map(([who, c]: [string, any]) => `<div><dt>${esc(t(WHO_NAMES[who] ?? who))}</dt><dd>${tx('{0} of {1} owned', storyNumber(c.owned), storyNumber(c.total))}</dd></div>`).join('')}</dl>
    ${planButtons(ed, 'clothes')}
    <div class="se-card">
      <h3>${tx('Pick pieces')}</h3>
      <div class="se-toolbar">
        <div class="segmented" role="radiogroup" aria-label="${tx('Character')}">${whoButtons}</div>
        <label class="se-search">${icons.search}<input type="search" data-se-input="wardrobe" value="${esc(ed.wardrobeSearch)}" placeholder="${tx('Search clothes')}" aria-label="${tx('Search clothes')}"></label>
      </div>
      ${results}
    </div>`
}

function sectionGarage(s: SaveSummary, ed: EditorState): string {
  const garage = s.garage ?? {}
  if (partProblem(garage)) return problemNote(garage)
  const props: any[] = garage.properties ?? []
  const cars: any[] = garage.vehicles ?? []
  const query = ed.garageSearch.trim().toLowerCase()
  const catalogue: any[] = (garage.catalogue ?? []).filter((c: any) => !c.owned && !c.reason && (!query || c.label.toLowerCase().includes(query) || c.class.toLowerCase().includes(query)))
  const queuedProps = new Set(((ed.pending.get('properties')?.edits.garage as any)?.properties?.give ?? []) as string[])
  const queuedCars = new Set((((ed.pending.get('cars')?.edits.garage as any)?.add ?? []) as any[]).map(a => a.model))
  const upgrades: any[] = garage.upgrades ?? []
  return `<p class="se-lead">${tx('Buy properties and garages, add cars to free spots, and fit upgrades to cars you own.')}</p>
    <div class="se-card">
      <h3>${tx('Properties & garages')}</h3>
      <div class="se-checks">${props.map(p => `<label class="se-check"><input type="checkbox" data-se-prop="${esc(p.id)}"${p.owned ? ' checked disabled' : queuedProps.has(p.id) ? ' checked' : ''}${p.experimental || !p.inGame ? ' disabled' : ''}>
        <span>${esc(p.label)}</span><small>${p.owned ? tx('Owned') : p.storyGiven ? tx('the story gives this one') : esc(p.kind)}</small></label>`).join('')}</div>
    </div>
    <div class="se-card">
      <h3>${tx('Your cars')} <span class="runtime-tag">${tx('{0} free spots', garage.freeSpots ?? 0)}</span></h3>
      ${cars.length ? `<ul class="se-list">${cars.map(c => `<li><span>${esc(c.label)}</span><small>${esc(c.owner ? t(WHO_NAMES[c.owner] ?? c.owner) : '')} · ${esc(c.where ?? '')}</small>
        <span class="se-row-actions">${c.where === 'storage' ? '' : upgrades.map(u => pendingButton(`upgrade:${c.key}:${u.id}`, u.label,
          { label: t('{0}: {1}', c.label, u.label), edits: { garage: { upgrades: [{ key: c.key, add: [u.id] }] } } })).join('')}</span></li>`).join('')}</ul>`
        : `<p class="save-empty">${tx('No cars stored yet.')}</p>`}
    </div>
    <div class="se-card">
      <h3>${tx('Add cars')}</h3>
      <p class="se-note">${tx('Only cars the game is known to keep in a garage are listed. Each needs a free spot.')}</p>
      ${!garage.freeSpots && !queuedProps.size ? `<p class="se-note warn">${tx('No free garage spot. Pick a garage under Properties above; it is bought before the cars are added.')}</p>` : ''}
      <label class="se-search">${icons.search}<input type="search" data-se-input="garage" value="${esc(ed.garageSearch)}" placeholder="${tx('Search cars')}" aria-label="${tx('Search cars')}"></label>
      <div class="se-checks">${catalogue.map(c => `<label class="se-check"><input type="checkbox" data-se-car="${esc(c.model)}"${queuedCars.has(c.model) ? ' checked' : ''}>
        <span>${esc(c.label)}</span><small>${esc(c.class)}</small></label>`).join('') || `<p class="save-empty">${tx('No cars match.')}</p>`}</div>
    </div>`
}

function sectionMap(s: SaveSummary, ed: EditorState): string {
  const map = s.map ?? {}
  const world = s.world ?? {}
  const contacts = map.contacts ?? {}
  const clock = world.clock ?? {}
  return `<p class="se-lead">${tx('Reveal the map, unlock the radio, add phone contacts or set the time of day.')}</p>
    ${planButtons(ed, 'map')}
    <div class="se-card">
      <h3>${tx('Time of day')}</h3>
      <div class="se-fields">
        ${numberField('hour', t('Hour'), clock.hour ?? 12, 0, 23, { label: t('Time of day to {0}:00', '{value}'), edits: { world: { time: { hour: '{value}', minute: 0 } } } })}
      </div>
    </div>
    ${contacts.add?.length ? `<div class="se-card">
      <h3>${tx('Phone contacts')}</h3>
      <p class="se-note">${tx('{0} contacts can be added.', contacts.add.length)}</p>
      ${pendingButton('contacts', t('Add every contact'), { label: t('Add every phone contact'), edits: { world: { contacts: { add: contacts.add.map((c: any) => c.id) } } } })}
    </div>` : ''}`
}

function sectionCompletion(s: SaveSummary, ed: EditorState): string {
  const comp = s.completion ?? {}
  const lines: any[] = comp.lines ?? []
  const sections = [...new Set(lines.map(l => l.section))]
  return `<p class="se-lead">${tx('Your 100% checklist as the game counts it. Each button finishes one part. Story completion only moves by playing.')}</p>
    ${problemNote(comp)}
    <dl class="se-facts"><div><dt>${tx('100% completion')}</dt><dd>${storyPercent(comp.overall?.stored)}</dd></div></dl>
    ${planButtons(ed, 'completion')}
    ${sections.map(sec => `<details class="se-group"><summary>${esc(sec)}</summary>
      <ul class="se-list">${lines.filter(l => l.section === sec).map(l => `<li class="${l.done ? 'done' : ''}">
        <span>${esc(l.label)}</span><small>${l.of != null ? `${esc(storyNumber(l.value))} / ${esc(storyNumber(l.of))}` : storyPercent(l.percent)}</small></li>`).join('')}</ul>
    </details>`).join('')}`
}

function sectionTrophies(s: SaveSummary, ed: EditorState): string {
  const trophies: any[] = Array.isArray(s.trophies) ? s.trophies : []
  return `<p class="se-lead">${tx('Profile awards and cheat codes. Using a cheat in the game turns off trophies and saving for that session.')}</p>
    ${planButtons(ed, 'trophies')}
    <label class="se-check inline"><input type="checkbox" data-se-option="cheatsEarly"${ed.cheatsEarly ? ' checked' : ''}>
      <span>${tx('Let cheats work before the story normally allows them')}</span></label>
    <details class="se-group"><summary>${tx('Trophies')} <span class="runtime-tag">${trophies.length}</span></summary>
      <ul class="se-list">${trophies.map(tr => `<li class="${tr.state === 'done' || tr.state === true ? 'done' : ''}"><span>${esc(tr.hidden ? t('Hidden trophy') : tr.name)}</span>
        <small>${esc(tr.grade)}${tr.reason === 'story' ? ' · ' + esc(t('earned by playing the story')) : ''}</small></li>`).join('')}</ul>
    </details>`
}

function sectionStats(s: SaveSummary, ed: EditorState): string {
  const stats: any[] = Array.isArray(s.stats) ? s.stats : []
  const cats = [...new Set(stats.map(x => x.category))]
  const tabs = cats.map(c => `<button type="button" class="seg-btn" role="radio" aria-checked="${ed.statsCategory === c}" data-se="stats-cat" data-value="${esc(c)}">${esc(statCategory(c))}</button>`).join('')
  const shown = stats.filter(x => x.category === ed.statsCategory)
  return `<p class="se-lead">${tx('The numbers the game keeps on your career. Changing most of them only changes what the stats screen shows.')}</p>
    <div class="segmented wrap" role="radiogroup" aria-label="${tx('Stat group')}">${tabs}</div>
    <div class="se-stats">${shown.map(st => `<div class="se-stat">
      <h4>${esc(st.label)} ${st.risk === 'danger' ? `<span class="runtime-tag warn">${esc(t('Careful'))}</span>` : ''}</h4>
      ${st.help ? `<p class="se-note">${esc(st.help)}</p>` : ''}
      <div class="se-fields">${(st.entries ?? []).map((e: any) => numberField(`stat:${e.group}:${e.row}`,
        (st.entries.length > 1 ? ownerName(e.owner) : t('Value')), e.value, 0, st.max ?? 999999999,
        { label: t('{0} ({1}) to {2}', st.label, ownerName(e.owner), '{value}'),
          edits: { stats: [{ group: e.group, row: e.row, base: e.base, qual: e.qual, owner: e.owner, value: e.value, newValue: '{value}', label: st.label }] } },
        '', e.type === 'float')).join('')}</div>
    </div>`).join('')}</div>`
}

function statCategory(key: string): string {
  switch (key) {
    case 'progress': return t('Progress')
    case 'records': return t('Records')
    case 'time': return t('Time')
    case 'wanted': return t('Wanted')
    case 'trophies': return t('Stunts')
    case 'skills': return t('Skills')
    case 'earnings': return t('Earnings')
    case 'gadgets': return t('Gadgets')
    default: return key
  }
}

function sectionStory(s: SaveSummary): string {
  const story = s.story ?? {}
  const chapters: any[] = story.chapters ?? []
  const missions: any[] = story.missions ?? []
  const held: any[] = story.heldBack ?? []
  return `<p class="se-lead">${tx('Where this save is in the story.')}</p>
    <div class="se-card">
      <h3>${tx('Change the mission')}</h3>
      <p>${tx('Play from any mission in any chapter, jump to the start of a chapter, or skip the one you are on.')}</p>
      <div class="se-row-actions"><button type="button" class="btn sm primary" data-se="story-pick">${tx('Pick a mission for this save')}</button></div>
    </div>
    ${chapters.map(ch => `<details class="se-group"${ch.done < ch.of ? ' open' : ''}><summary>${tx('Chapter {0}', ch.n)} <span class="runtime-tag">${tx('{0} of {1}', ch.done, ch.of)}</span></summary>
      <ul class="se-list">${missions.filter(m => m.chapter === ch.n).map(m => `<li class="${m.done ? 'done' : ''}"><span>${esc(m.title)}</span><small>${m.done ? tx('Done') : m.optional ? tx('Optional') : ''}</small></li>`).join('')}</ul>
    </details>`).join('')}
    ${held.length ? `<div class="se-card"><h3>${tx('Held back for the story')}</h3>
      <p class="se-note">${tx('These rewards come from missions you have not played yet. The editor leaves them for the mission to give, so the mission still works.')}</p>
      <ul class="se-list">${held.map(h => `<li><span>${esc(h.title)}</span><small>${tx('Chapter {0}', h.chapter)}</small></li>`).join('')}</ul></div>` : ''}`
}

function clearPending(ed: EditorState): void {
  ed.pending.clear()
  ed.rows.picks.clear()
}

function rowCats(ed: EditorState): RowCategory[] {
  return Array.isArray(ed.summary?.rows) ? ed.summary!.rows : []
}

function syncRowStep(ed: EditorState, cat: RowCategory | undefined): void {
  if (!cat) return
  for (const key of [...ed.pending.keys()]) if (key === 'rows:' + cat.key || key.startsWith(`rows:${cat.key}:`)) ed.pending.delete(key)
  for (const [key, step] of stepsFor(cat, ed.rows.picks.get(cat.key))) ed.pending.set(key, step)
  ed.lastResult = undefined
}

// Money and ammo name rows by position, which other changes can shift, so they go first. Clearing a wardrobe comes
// before any clothes are added, so clear-then-add keeps the new pieces. A garage bought here is where new cars
// park, and standouts need an indoor spot before plain cars take one; a standout weapon's base gun comes from the
// weapons step.
function stepRank(key: string): number {
  const k = key.replace(/^rows:/, '').split(':')[0]
  if (k === 'money' || k.startsWith('ammo') || key === 'ammo') return 0
  if (k === 'wardrobe-tools') return 1
  if (k === 'properties' || k === 'homes') return 1
  if (k === 'standouts') return 2
  if (k === 'cars' || /^(bikes|more-vehicles|car-|police|armed|edition)/.test(k)) return 3
  if (k === 'standout-guns') return 5
  return 4
}

function sectionName(sections: SaveSection[] | undefined, index: number): string {
  const s = sections?.[index]
  if (!s) return t('Section {0}', index + 1)
  return s.name ? t(s.name) : t('Section {0}', s.id)
}

function valueKey(v: { section: number; path: (string | number)[] }): string {
  return v.section + ':' + JSON.stringify(v.path)
}

function valueLabel(sections: SaveSection[] | undefined, v: SaveValue): string {
  return [sectionName(sections, v.section), ...v.path.map(p => typeof p === 'number' ? '#' + p : p)].join(' › ')
}

function valueText(v: SaveValue): string {
  return v.value === null ? '' : String(v.value)
}

function valueInput(ed: EditorState, v: SaveValue): string {
  const key = valueKey(v)
  const edit = ed.values.edits.get(key)
  const shown = edit ? edit.value : valueText(v)
  const label = valueLabel(ed.values.sections, v)
  const common = `data-se-value="${esc(key)}" data-section="${v.section}" data-path="${esc(JSON.stringify(v.path))}" data-old="${esc(valueText(v))}" data-label="${esc(label)}" aria-label="${esc(label)}"${editorBlocked() ? ' disabled' : ''}`
  if (v.kind === 'bool') {
    return `<select ${common}>${['true', 'false'].map(o => `<option value="${o}"${shown === o ? ' selected' : ''}>${o === 'true' ? tx('On') : tx('Off')}</option>`).join('')}</select>`
  }
  if (v.kind === 'null') return `<span class="se-value-fixed">${tx('Empty')}</span>`
  return `<input type="text" ${common} value="${esc(shown)}"${v.kind === 'number' ? ' inputmode="decimal"' : ''} spellcheck="false">`
}

function sectionValues(ed: EditorState): string {
  const vs = ed.values
  const busy = editorBlocked() || vs.loading
  const sections = vs.sections ?? []
  const total = sections.reduce((n, s) => n + s.values, 0)
  const options = [`<option value="all"${vs.section === 'all' ? ' selected' : ''}>${tx('All sections ({0} values)', total.toLocaleString(getLanguage()))}</option>`]
    .concat(sections.map(s => `<option value="${s.index}"${vs.section === String(s.index) ? ' selected' : ''}>${esc(sectionName(sections, s.index))} (${s.values.toLocaleString(getLanguage())})</option>`))
  const page = vs.page
  const rows = page?.rows ?? []
  const from = page && page.total ? page.offset + 1 : 0
  const to = page ? page.offset + rows.length : 0
  const pager = page && page.total > rows.length ? `<div class="se-row-actions">
      <button type="button" class="btn sm" data-se="values-page" data-value="${Math.max(0, page.offset - 200)}"${page.offset > 0 && !busy ? '' : ' disabled'}>${tx('Previous')}</button>
      <button type="button" class="btn sm" data-se="values-page" data-value="${page.offset + 200}"${to < page.total && !busy ? '' : ' disabled'}>${tx('Next')}</button>
    </div>` : ''
  const count = vs.edits.size
  return `<p class="se-lead">${tx('Every value in the save, as the game stores it. Search for a name, or for a number you can see in the game such as your cash to find where it is kept, then type a new value and save.')}</p>
    <p class="se-note">${tx('Values the game does not expect can stop a save from loading. Moonshine backs up the save before every change, so you can put it back from Backups.')}</p>
    <div class="se-toolbar">
      <label class="se-values-section">
        <select data-se-select="values-section" aria-label="${tx('Section')}"${busy ? ' disabled' : ''}>${options.join('')}</select></label>
      <label class="se-search">${icons.search}<input type="search" data-se-query value="${esc(vs.query)}" placeholder="${tx('Search names or values')}" aria-label="${tx('Search names or values')}"></label>
      <button type="button" class="btn sm" data-se="values-find"${busy ? ' disabled' : ''}>${tx('Find')}</button>
    </div>
    ${vs.error ? `<p class="se-note warn" role="alert">${esc(backendText(vs.error))}</p>` : ''}
    ${vs.loading ? `<p class="save-empty" role="status">${tx('Reading the save…')}</p>` : page ? `<p class="se-note" role="status">${page.total
      ? tx('{0} values match. Showing {1} to {2}.', page.total.toLocaleString(getLanguage()), from.toLocaleString(getLanguage()), to.toLocaleString(getLanguage()))
      : tx('No values match. Try part of a name, or the exact number.')}</p>` : ''}
    ${rows.length && !vs.loading ? `<div class="se-values">${rows.map(v => `<div class="se-value${vs.edits.has(valueKey(v)) ? ' changed' : ''}">
      <code class="se-value-path" title="${esc(valueLabel(sections, v))}">${esc(valueLabel(sections, v))}</code>
      ${valueInput(ed, v)}
    </div>`).join('')}</div>` : ''}
    ${pager}
    <div class="se-pending-bar se-values-bar${count ? ' dirty' : ''}">
      <span>${count ? `<strong class="se-unsaved">${tx('Unsaved changes')}</strong> ` : ''}${count === 1 ? tx('1 value changed') : count ? tx('{0} values changed', count) : tx('Change a value above, then save.')}</span>
      <button type="button" class="btn sm ghost" data-se="values-discard"${count && !busy ? '' : ' disabled'}>${tx('Discard')}</button>
      <button type="button" class="btn sm primary" data-se="values-save"${count && !busy ? '' : ' disabled'}>${icons.check}<span>${tx('Apply to save')}</span></button>
    </div>`
}

async function loadValues(ed: EditorState, offset = 0): Promise<void> {
  const id = ed.openId
  if (!id) return
  const vs = ed.values
  vs.loading = true
  vs.error = undefined
  redrawEditor()
  try {
    if (!vs.sections) vs.sections = await listSaveSections(ed.dataDir, id)
    const section = vs.section === 'all' ? null : Number(vs.section)
    const page = await findSaveValues(ed.dataDir, id, section, vs.query, offset)
    if (editor !== ed || ed.openId !== id) return
    vs.page = page
  } catch (error) {
    if (editor === ed) vs.error = String(error)
  } finally {
    vs.loading = false
    redrawEditor()
  }
}

async function saveValues(ed: EditorState): Promise<void> {
  const id = ed.openId
  const vs = ed.values
  if (!id || !vs.edits.size || editorBlocked()) return
  const list = [...vs.edits.values()]
  const body = `<ul class="se-confirm-list">${list.map(e => `<li><code>${esc(e.label)}</code>: ${esc(e.old)} → <strong>${esc(e.value)}</strong></li>`).join('')}</ul>
    <p>${tx('The save is backed up first.')}</p>`
  if (!await confirmAction(list.length === 1 ? t('Save the changed value?') : t('Save {0} changed values?', list.length), body, t('Apply to save'))) return
  ed.busy = t('Saving…')
  redrawEditor()
  try {
    const saved = await setSaveValues(ed.dataDir, id, list.map(({ section, path, value }) => ({ section, path, value })))
    if (editor !== ed) return
    vs.edits.clear()
    if (saved.save && ed.saves) ed.saves = ed.saves.map(s => s.id === id ? saved.save! : s)
    setNotice(saved.changed === 1 ? t('Saved 1 value. The version from before is kept under Backups.') : t('Saved {0} values. The version from before is kept under Backups.', saved.changed))
  } finally {
    ed.busy = undefined
  }
  await Promise.all([loadValues(ed, vs.page?.offset ?? 0), reloadSummary()])
}

function sectionQuick(ed: EditorState): string {
  const disabled = editorBlocked() ? ' disabled' : ''
  return `<p class="se-lead">${tx('Pick what to unlock, then review the list of changes before anything is written.')}</p>
    <div class="se-quick">${QUICK_ACTIONS.map(({ key, label, help }) => `<label class="se-quick-item">
      <input type="checkbox" data-se-quick="${key}"${ed.quick.has(key) ? ' checked' : ''}>
      <span><strong>${tx(label)}</strong><small>${tx(help)}</small></span></label>`).join('')}</div>
    <label class="se-check inline"><input type="checkbox" data-se-option="keepStory"${ed.keepStory ? ' checked' : ''}>
      <span>${tx('Keep story rewards for their missions (recommended)')}</span></label>
    ${ed.heldBack ? `<p class="se-note">${tx('{0} items for Lucia and {1} for Jason are held back for missions you have not played.', ed.heldBack.lucia ?? 0, ed.heldBack.jason ?? 0)}</p>` : ''}
    <div class="se-row-actions">
      <button type="button" class="btn primary" data-se="unlock-all"${disabled}>${icons.spark}<span>${tx('Unlock everything')}</span></button>
      <button type="button" class="btn" data-se="queue-quick"${ed.quick.size ? disabled : ' disabled'}>${tx('Add selected to changes')}</button>
    </div>`
}

function pendingBar(ed: EditorState): string {
  const count = ed.pending.size
  const disabled = editorBlocked() ? ' disabled' : ''
  const result = ed.lastResult
  const failed = result?.results.filter(r => !r.ok) ?? []
  return `<div class="se-pending${count ? ' dirty' : ''}" role="region" aria-label="${tx('Changes')}">
    ${result ? `<div class="se-result" role="status">
      <strong>${result.changed ? tx('Save updated with {0} changes. The version from before is kept under Backups.', result.results.reduce((n, r) => n + (r.changes ?? 0), 0)) : tx('Nothing needed changing.')}</strong>
      ${failed.length ? `<ul>${failed.map(f => `<li>${esc(stepLabel(f.label))}: ${esc(errorText(f.error?.code ?? ''))}${f.error?.detail && f.error.detail !== f.error.code ? ` <small>${esc(f.error.detail)}</small>` : ''}</li>`).join('')}</ul>` : ''}
    </div>` : ''}
    <div class="se-pending-bar">
      <span>${count ? `<strong class="se-unsaved">${tx('Unsaved changes')}</strong> ${tx('{0} changes not saved yet', count)}` : tx('No changes yet. Pick some above.')}</span>
      <button type="button" class="btn sm ghost" data-se="discard"${count ? disabled : ' disabled'}>${tx('Discard')}</button>
      <button type="button" class="btn sm primary" data-se="apply"${count ? disabled : ' disabled'}>${icons.check}<span>${tx('Apply to save')}</span></button>
    </div>
  </div>`
}

export function renderSaveEditor(): string {
  const ed = editor!
  const save = ed.saves?.find(s => s.id === ed.openId)
  const s = ed.summary
  const nav = EDITOR_SECTIONS.map(({ key, label }) => `<button type="button" class="se-nav-item" role="tab" aria-selected="${ed.section === key}"
    data-se="section" data-value="${key}" id="se-tab-${key}">${tx(label)}</button>`).join('')
  let body = ''
  if (ed.summaryError) body = `<p class="se-note warn" role="alert">${esc(backendText(ed.summaryError))}</p>`
  else if (!s) body = `<p class="save-empty" role="status">${tx('Reading the save…')}</p>`
  else {
    switch (ed.section) {
      case 'quick': body = sectionQuick(ed); break
      case 'money': body = sectionMoney(s); break
      case 'characters': body = sectionCharacters(s); break
      case 'relationship': body = sectionRelationship(s); break
      case 'weapons': body = sectionWeapons(s); break
      case 'wardrobe': body = sectionWardrobe(s, ed); break
      case 'garage': body = sectionGarage(s, ed); break
      case 'map': body = sectionMap(s, ed); break
      case 'completion': body = sectionCompletion(s, ed); break
      case 'trophies': body = sectionTrophies(s, ed); break
      case 'stats': body = sectionStats(s, ed); break
      case 'story': body = sectionStory(s); break
      case 'values': body = sectionValues(ed); break
      case 'rows': body = renderRows(rowCats(ed), ed.rows, editorBlocked() ? ' disabled' : ''); break
    }
  }
  return `<div class="save-editor">
    <header class="se-head">
      <button type="button" class="btn sm ghost" data-se="close" id="se-back">${icons.revert}<span>${tx('All saves')}</span></button>
      <div class="se-head-title">
        <h2 id="se-heading" tabindex="-1"><bdi>${esc((save?.title ?? '').replace(/^\(Autosave\)\s*/, ''))}</bdi></h2>
        <p class="runtime-detail">${save ? `${openedProfile() ? `${esc(openedProfile()!.name)} · ` : ''}${esc(slotName(save))} · ${esc(saveDate(save.savedAt))} · ${tx('Story progress {0}', storyPercent(save.percent))}` : ''}</p>
      </div>
      ${ed.busy ? `<span class="runtime-detail" role="status">${esc(ed.busy)}</span>` : ''}
    </header>
    <p class="se-howto">${tx('How it works: pick a section on the left and change what you want. Changes wait in the bar at the bottom until you press Apply to save, which backs up the save first. Then load this save from the game’s Load Game menu.')}</p>
    <div class="se-body">
      <nav class="se-nav" role="tablist" aria-label="${tx('Save editor sections')}">${nav}</nav>
      <section class="se-panel" role="tabpanel" aria-labelledby="se-tab-${ed.section}">${body}</section>
    </div>
    ${ed.section === 'values' ? '' : pendingBar(ed)}
  </div>`
}

// --- actions --------------------------------------------------------------------

function fillTemplate(template: string, value: number): EditStep {
  return JSON.parse(template, (_, v) => v === '{value}' ? value : typeof v === 'string' ? v.replace('{value}', String(value)) : v)
}

async function openSave(id: string): Promise<void> {
  const ed = editor
  if (!ed) return
  ed.openId = id
  ed.summary = undefined
  ed.summaryError = undefined
  ed.plan = undefined
  clearPending(ed)
  ed.lastResult = undefined
  ed.section = 'quick'
  ed.values = freshValues()
  ed.rows = freshRows()
  redrawEditor()
  el('se-heading')?.focus()
  await reloadSummary()
}

async function reloadSummary(): Promise<void> {
  const ed = editor
  if (!ed?.openId) return
  const id = ed.openId
  try {
    const [summary, plan] = await Promise.all([
      readStorySave(ed.dataDir, id),
      planSaveEdits(ed.dataDir, id, QUICK_ACTIONS.map(a => a.key), { keepStory: ed.keepStory, cheatsEarly: ed.cheatsEarly }),
    ])
    if (editor !== ed || ed.openId !== id) return
    ed.summary = summary
    ed.plan = plan.steps
    ed.heldBack = plan.heldBack
  } catch (error) {
    if (editor === ed && ed.openId === id) ed.summaryError = String(error)
  }
  redrawEditor()
}

async function replan(): Promise<void> {
  const ed = editor
  if (!ed?.openId) return
  try {
    const plan = await planSaveEdits(ed.dataDir, ed.openId, QUICK_ACTIONS.map(a => a.key), { keepStory: ed.keepStory, cheatsEarly: ed.cheatsEarly })
    for (const key of [...ed.pending.keys()]) if (key.startsWith('plan:')) ed.pending.delete(key)
    ed.plan = plan.steps
    ed.heldBack = plan.heldBack
  } catch (error) {
    setNotice(error, true)
  }
  redrawEditor()
}

function queueQuick(ed: EditorState): void {
  for (const step of ed.plan ?? []) {
    if (step.action && ed.quick.has(step.action)) ed.pending.set('plan:' + step.label, step)
  }
}

async function applyPending(): Promise<void> {
  const ed = editor
  if (!ed?.openId || !ed.pending.size || editorBlocked()) return
  // Properties first: a garage bought in the same save is where the new cars park.
  const steps = [...ed.pending.entries()].sort(([a], [b]) => stepRank(a) - stepRank(b)).map(([, step]) => step)
  redrawEditor()
  const list = steps.map(s => `<li>${esc(stepLabel(s.label))}</li>`).join('')
  const ok = await confirmAction(t('Save these changes?'), `
    <ul class="se-confirm-list">${list}</ul>
    <p>${tx('Moonshine backs up all your saves first, writes the changes as a new version of this save, and checks that it reads back before finishing.')}</p>
    <p>${tx('Close the game before saving. Load the save from the game menu to see the changes.')}</p>`, t('Apply to save'))
  if (!ok || editor !== ed || editorBlocked()) return
  ed.busy = t('Saving changes…')
  redrawEditor()
  try {
    const result = await applySaveEdits(ed.dataDir, ed.openId, steps)
    ed.lastResult = result
    clearPending(ed)
    if (result.save && ed.saves) ed.saves = ed.saves.map(s => s.id === result.save!.id ? result.save! : s)
    ed.busy = undefined
    await reloadSummary()
  } catch (error) {
    setNotice(error, true)
  } finally {
    ed.busy = undefined
    redrawEditor()
  }
}

function toggleGun(ed: EditorState, who: string, group: GunGroup, id: string, on: boolean): void {
  const key = `guns:${who}:${group}`
  const current = new Set(gunPicks(ed.pending.get(key), who, group))
  if (on) current.add(id)
  else current.delete(id)
  const name = who === 'both' ? t('Both') : t(WHO_NAMES[who] ?? who)
  if (current.size) ed.pending.set(key, { label: t('{0}: {1} weapons', name, current.size), edits: gunEdits(who, group, [...current]) })
  else ed.pending.delete(key)
}

function toggleItem(ed: EditorState, who: string, id: string, on: boolean): void {
  const current = ((ed.pending.get('wardrobe')?.edits.items as { add: { owner: string; item: string }[] } | undefined)?.add ?? [])
    .filter(x => !(x.owner === who && x.item === id))
  if (on) current.push({ owner: who, item: id })
  if (current.length) ed.pending.set('wardrobe', { label: t('{0} clothing pieces', current.length), edits: { items: { add: current } } })
  else ed.pending.delete('wardrobe')
}

function toggleList(ed: EditorState, key: string, id: string, on: boolean): void {
  const step = ed.pending.get(key)
  const garage = (step?.edits.garage ?? {}) as any
  if (key === 'properties') {
    const ids = new Set<string>(garage.properties?.give ?? [])
    if (on) ids.add(id)
    else ids.delete(id)
    if (ids.size) ed.pending.set(key, { label: t('{0} properties', ids.size), edits: { garage: { properties: { give: [...ids] } } } })
    else ed.pending.delete(key)
  } else {
    const adds: any[] = (garage.add ?? []).filter((a: any) => a.model !== id)
    if (on) adds.push({ model: id, record: 'auto' })
    if (adds.length) ed.pending.set(key, { label: t('{0} cars', adds.length), edits: { garage: { add: adds } } })
    else ed.pending.delete(key)
  }
}

export async function runSaveEditorAction(target: HTMLElement): Promise<void> {
  const dataDir = state.config.paths.dataDir
  if (!dataDir) return
  const ed = editorFor(dataDir)
  const { se, id, key, value, who, group } = target.dataset
  try {
    switch (se) {
      case 'open':
        if (id && !editorBlocked()) {
          setNotice()
          await openSave(id)
        }
        return
      case 'close':
        if (ed.pending.size && !await confirmAction(t('Leave without applying?'),
          `<p>${tx('{0} changes not saved yet', ed.pending.size)}. ${tx('They are dropped and the save stays as it is.')}</p>`,
          t('Leave without applying'), t('Keep editing'), true)) return
        ed.openId = undefined
        ed.summary = undefined
        clearPending(ed)
        redrawEditor()
        openGroup('story-saves')
        el('story-saves-heading')?.scrollIntoView({ block: 'start' })
        return
      case 'story-pick': {
        const open = ed.openId
        ed.openId = undefined
        ed.summary = undefined
        clearPending(ed)
        redrawEditor()
        if (open) await pickStorySave(open)
        return
      }
      case 'sort': ed.sort = (value as StorySort) ?? 'newest'; redrawEditor(); return
      case 'section':
        ed.section = (value as EditorSection) ?? 'quick'
        redrawEditor()
        el('se-tab-' + ed.section)?.focus()
        if (ed.section === 'values' && !ed.values.page && !ed.values.loading) await loadValues(ed)
        return
      case 'values-find': {
        const box = document.querySelector<HTMLInputElement>('[data-se-query]')
        if (box) ed.values.query = box.value
        await loadValues(ed)
        return
      }
      case 'values-page': await loadValues(ed, Number(value) || 0); return
      case 'values-discard': ed.values.edits.clear(); redrawEditor(); return
      case 'values-save': await saveValues(ed); return
      case 'stats-cat': ed.statsCategory = value ?? 'progress'; redrawEditor(); return
      case 'wardrobe-who': ed.wardrobeWho = value ?? 'lucia'; redrawEditor(); return
      case 'fetch-key':
        if (editorBlocked()) return
        ed.busy = t('Downloading the save key…')
        redrawEditor()
        try { await fetchSaveKey(dataDir) } finally { ed.busy = undefined }
        setNotice(t('Save key ready. You can edit your story saves now.'))
        await refreshStorySaves()
        return
      case 'load-key': {
        const chosen = await open({ title: t('Select the save key file'), multiple: false, directory: false })
        if (typeof chosen !== 'string') return
        await loadSaveKey(dataDir, chosen)
        setNotice(t('Save key ready. You can edit your story saves now.'))
        await refreshStorySaves()
        return
      }
      case 'forget-key':
        if (!await confirmAction(t('Remove the save key?'), `<p>${tx('Your saves stay as they are. You need the key again to edit them.')}</p>`, t('Remove'), t('Cancel'), true)) return
        await forgetSaveKey(dataDir)
        await refreshStorySaves()
        return
      case 'copy': {
        const dest = id ? ed.copyTarget[id] : ''
        const save = ed.saves?.find(s => s.id === id)
        if (!id || !dest || !save || editorBlocked()) return
        const replaced = ed.saves?.find(s => s.slot === dest)
        const ok = await confirmAction(t('Copy this save?'), `<p><bdi>${esc(save.title.replace(/^\(Autosave\)\s*/, ''))}</bdi> · ${esc(slotName(save))} → ${esc(t('Slot {0}', Number(dest.slice(4)) + 1))}</p>
          ${replaced ? `<p class="save-warning">${tx('This replaces {0} in that slot. All saves are backed up first.', replaced.title)}</p>` : `<p>${tx('All saves are backed up first.')}</p>`}`, t('Copy'))
        if (!ok) return
        ed.busy = t('Copying…')
        redrawEditor()
        try { ed.saves = await copySaveToSlot(dataDir, id, dest) } finally { ed.busy = undefined }
        delete ed.copyTarget[id]
        setNotice(t('Save copied. Load it from the game menu.'))
        redrawEditor()
        void afterSlotChange()
        return
      }
      case 'delete': {
        const save = ed.saves?.find(s => s.id === id)
        if (!id || !save || editorBlocked()) return
        const name = save.title.replace(/^\(Autosave\)\s*/, '')
        const ok = await confirmAction(t('Delete this save?'), `<p><bdi>${esc(name)}</bdi> · ${esc(slotName(save))} · ${esc(t('Story progress {0}', storyPercent(save.percent)))}</p>
          <p>${tx('The save leaves this profile and the game no longer shows it. A backup of all your saves is made first, so you can bring it back from Backups at the bottom of this page.')}</p>`,
          t('Delete save'), t('Cancel'), true)
        if (!ok) return
        ed.busy = t('Deleting…')
        redrawEditor()
        try { ed.saves = await deleteStorySave(dataDir, id) } finally { ed.busy = undefined }
        setNotice(t('Deleted {0}. A copy is kept under Backups.', slotName(save)))
        redrawEditor()
        void afterSlotChange()
        return
      }
      case 'toggle-step': {
        if (!key) return
        if (ed.pending.has(key)) ed.pending.delete(key)
        else ed.pending.set(key, JSON.parse(target.dataset.step ?? '{}'))
        ed.lastResult = undefined
        redrawEditor()
        return
      }
      case 'max': {
        const input = document.querySelector<HTMLInputElement>(`[data-se-number="${CSS.escape(key ?? '')}"]`)
        if (!input) return
        input.value = input.dataset.max ?? input.value
        input.dispatchEvent(new Event('change', { bubbles: true }))
        return
      }
      case 'guns-all':
        for (const box of document.querySelectorAll<HTMLInputElement>(`[data-se-gun][data-who="${CSS.escape(who ?? '')}"][data-group="${CSS.escape(group ?? '')}"]`)) {
          box.checked = true
          toggleGun(ed, who!, group as GunGroup, box.dataset.seGun!, true)
        }
        redrawEditor()
        return
      case 'load-catalog':
        ed.busy = t('Loading the catalog…')
        redrawEditor()
        try { ed.catalog = (await saveEditorCatalog(dataDir)).items } catch (error) { ed.catalogError = String(error) } finally { ed.busy = undefined }
        redrawEditor()
        return
      case 'unlock-all':
        ed.quick = new Set(QUICK_ACTIONS.map(a => a.key))
        queueQuick(ed)
        setNotice(t('Everything is ready to unlock. Press Apply to save to write it to the save.'))
        redrawEditor()
        document.querySelector<HTMLElement>('[data-se="apply"]')?.focus()
        return
      case 'queue-quick':
        queueQuick(ed)
        redrawEditor()
        return
      case 'discard':
        clearPending(ed)
        redrawEditor()
        return
      case 'row-cat':
        ed.rows.category = value ?? ''
        redrawEditor()
        return
      case 'row-more':
        if (target.dataset.cat) ed.rows.open.add(target.dataset.cat)
        redrawEditor()
        return
      case 'row-pick':
        syncRowStep(ed, pickRow(rowCats(ed), ed.rows, target.dataset.cat ?? '', target.dataset.row ?? ''))
        redrawEditor()
        return
      case 'row-all':
        syncRowStep(ed, pickAll(rowCats(ed), ed.rows, target.dataset.cat ?? ''))
        redrawEditor()
        return
      case 'apply':
        await applyPending()
        return
    }
  } catch (error) {
    ed.busy = undefined
    setNotice(backendText(String(error)), true)
    redrawEditor()
  }
}

export function isSaveEditorField(target: HTMLElement): boolean {
  const d = target.dataset
  return !!(d.seInput || d.seCopyTarget || d.seNumber || d.seGun || d.seItem || d.seProp || d.seCar || d.seQuick || d.seOption || d.seSelect
    || d.seQuery !== undefined || d.seValue || d.seRow || d.seRowPreset)
}

export function onSaveEditorInput(target: HTMLInputElement | HTMLSelectElement, committed: boolean): void {
  const dataDir = state.config.paths.dataDir
  if (!dataDir) return
  const ed = editorFor(dataDir)
  const data = target.dataset
  if (data.seInput) {
    if (data.seInput === 'search') ed.search = target.value
    else if (data.seInput === 'wardrobe') ed.wardrobeSearch = target.value
    else if (data.seInput === 'garage') ed.garageSearch = target.value
    else if (data.seInput === 'rows') ed.rows.search = target.value
    if (committed) {
      const focusKey = data.seInput
      redrawEditor()
      const again = document.querySelector<HTMLInputElement>(`[data-se-input="${focusKey}"]`)
      again?.focus()
      again?.setSelectionRange(again.value.length, again.value.length)
    }
    return
  }
  if (!committed) return
  if (data.seQuery !== undefined) {
    ed.values.query = target.value
    void loadValues(ed)
    return
  }
  if (data.seSelect === 'values-section') {
    ed.values.section = target.value
    void loadValues(ed)
    return
  }
  if (data.seRow || data.seRowPreset) {
    const raw = target.value.trim()
    if (data.seRowPreset !== undefined && raw === '') return
    syncRowStep(ed, pickRow(rowCats(ed), ed.rows, data.cat ?? '', data.seRow ?? data.seRowPreset ?? '', raw === '' ? null : Number(raw)))
    redrawEditor()
    return
  }
  if (data.seValue) {
    const typed = target.value.trim()
    if (typed === data.old) ed.values.edits.delete(data.seValue)
    else ed.values.edits.set(data.seValue, { section: Number(data.section), path: JSON.parse(data.path ?? '[]'), value: typed, old: data.old ?? '', label: data.label ?? '' })
    redrawEditor()
    return
  }
  if (data.seCopyTarget) {
    ed.copyTarget[data.seCopyTarget] = target.value
    redrawEditor()
    return
  }
  const input = target as HTMLInputElement
  if (data.seNumber && data.template) {
    const min = Number(data.min)
    const max = Number(data.max)
    const raw = Number(input.value)
    const value = data.decimals ? Math.round(raw * 1000) / 1000 : Math.round(raw)
    if (!Number.isFinite(value)) return
    const clamped = Math.max(min, Math.min(max, value))
    input.value = String(clamped)
    if (String(clamped) === input.defaultValue) ed.pending.delete(data.seNumber)
    else ed.pending.set(data.seNumber, fillTemplate(data.template, clamped))
  } else if (data.seGun) {
    toggleGun(ed, data.who!, data.group as GunGroup, data.seGun, input.checked)
  } else if (data.seItem) {
    toggleItem(ed, data.who!, data.seItem, input.checked)
  } else if (data.seProp) {
    toggleList(ed, 'properties', data.seProp, input.checked)
  } else if (data.seCar) {
    toggleList(ed, 'cars', data.seCar, input.checked)
  } else if (data.seQuick) {
    if (input.checked) ed.quick.add(data.seQuick)
    else ed.quick.delete(data.seQuick)
  } else if (data.seOption === 'keepStory' || data.seOption === 'cheatsEarly') {
    ed[data.seOption] = input.checked
    void replan()
    return
  } else if (data.seSelect?.startsWith('profile:')) {
    const who = data.who!
    const profile = (ed.summary?.player?.profiles ?? []).find((p: any) => p.key === target.value)
    // The breaking-point profiles live in the level; the others are a score with the level back at 0.
    const change = profile?.level ? { profile: profile.value, profileLevel: profile.level } : { profile: profile?.value, profileForce: true }
    if (profile) ed.pending.set('profile:' + who, {
      label: t('{0}: criminal profile {1}', t(WHO_NAMES[who] ?? who), profile.name),
      edits: { world: { [who]: change } },
    })
  }
  ed.lastResult = undefined
  redrawEditor()
}
