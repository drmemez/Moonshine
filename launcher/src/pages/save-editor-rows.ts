import type { EditStep } from '../api/save-editor'
import { getLanguage, t } from '../i18n'
import { tx } from '../render'
import { esc } from '../ui'

/** One thing the save editor can change: switched on, or set to an amount. */
export type RowItem = {
  id: string
  label: string
  help?: string
  kind: 'toggle' | 'value'
  /** Already true in this save (toggles), shown as done. */
  done?: boolean
  /** Why the game doesn't allow this one yet; the row shows but can't be picked. */
  locked?: string
  value?: number
  min?: number
  max?: number
  decimals?: boolean
  presets?: { label: string; value: number }[]
  /** The edits for this row; value rows put the amount where '{value}' is. */
  edits: Record<string, unknown>
}

export type RowCategory = {
  key: string
  group: string
  help?: string
  /** Picking a row drops the category's other picks (one teleport spot, one profile). */
  single?: boolean
  /** Each row saves as its own change, so one the game refuses doesn't hold back the rest. */
  separate?: boolean
  /** At most this many picks (free outfit slots). */
  limit?: number
  rows: RowItem[]
}

const WHO_SUFFIX = /-(lucia|jason)$/

const CAT_NAMES: Record<string, () => string> = {
  boosts: () => t('One-tap boosts'),
  money: () => t('Money'),
  ammo: () => t('Ammo'),
  supplies: () => t('Supplies'),
  guns: () => t('Weapons'),
  variants: () => t('Weapon editions and finishes'),
  skills: () => t('Skills & armour'),
  'clothes-tops': () => t('Clothes: tops'),
  'clothes-bottoms': () => t('Clothes: bottoms'),
  'clothes-shoes': () => t('Clothes: shoes'),
  'clothes-hats': () => t('Clothes: hats'),
  'clothes-glasses': () => t('Clothes: glasses'),
  'clothes-jewellery': () => t('Clothes: jewellery'),
  'clothes-underwear': () => t('Clothes: underwear'),
  'clothes-watches': () => t('Clothes: watches'),
  tools: () => t('Tools & phone'),
  'barber-style': () => t('Hairstyle'),
  'barber-colour': () => t('Hair colour'),
  'barber-beard': () => t('Beard'),
  'barber-beardColour': () => t('Beard colour'),
  'barber-brows': () => t('Brows'),
  'barber-lashes': () => t('Lashes'),
  'look-makeup': () => t('Looks: make-up'),
  'look-nail_polish': () => t('Looks: nail polish'),
  'look-toenail_polish': () => t('Looks: toenail polish'),
  'look-piercing': () => t('Looks: piercings'),
  'look-grillz': () => t('Looks: grillz'),
  'look-tattoo': () => t('Looks: tattoos'),
  outfits: () => t('Saved outfits'),
  looks: () => t('Custom outfits'),
  profile: () => t('Criminal profile'),
  'standout-guns': () => t('Standout weapons'),
  'wardrobe-tools': () => t('Wardrobe tools'),
  cars: () => t('Add cars'),
  bikes: () => t('Add bikes'),
  'more-vehicles': () => t('Add other vehicles'),
  car: () => t('Cars in their name'),
  standouts: () => t('Standout cars'),
  police: () => t('Police cars'),
  armed: () => t('Armed vehicles'),
  edition: () => t('Edition cars'),
  homes: () => t('Garages & homes'),
  'my-cars': () => t('Your cars'),
  finish: () => t('Paint finish for every car'),
  world: () => t('World & map'),
  contacts: () => t('Phone contacts'),
  teleport: () => t('Teleport'),
  collectibles: () => t('Collectibles & 100%'),
  challenges: () => t('Challenges'),
  activities: () => t('Activities'),
  ranges: () => t('Shooting ranges'),
  robberies: () => t('Robberies & fencing'),
  'robbery-spots': () => t('Robbery locations'),
  gyms: () => t('Gym memberships'),
  hoops: () => t('Basketball hoops'),
  places: () => t('Map: places'),
  regions: () => t('Map: regions'),
  'compendium-animals': () => t('Compendium: animals'),
  'compendium-vehicles': () => t('Compendium: vehicles'),
  'compendium-weapons': () => t('Compendium: weapons'),
  cheats: () => t('Cheats'),
  trophies: () => t('Trophies'),
  awards: () => t('Awards'),
  'stats-combat': () => t('Stats: combat'),
  'stats-crime': () => t('Stats: crime & theft'),
  'stats-wellbeing': () => t('Stats: wellbeing & time'),
  'stats-money': () => t('Stats: money'),
  'stats-progress': () => t('Stats: progress'),
  'stats-other': () => t('Stats: everything else'),
}

const GROUP_NAMES: Record<string, () => string> = {
  Quick: () => t('Quick'),
  'Money & inventory': () => t('Money & inventory'),
  Lucia: () => t('Lucia'),
  Jason: () => t('Jason'),
  'Lucia & Jason': () => t('Lucia & Jason'),
  'Cars & homes': () => t('Cars & homes'),
  'Map & world': () => t('Map & world'),
  '100% & collectibles': () => t('100% & collectibles'),
  'Trophies & cheats': () => t('Trophies & cheats'),
  Stats: () => t('Stats'),
}

/** The category's name in the list: "Ammo"; with its owner where the list mixes both, "Lucia: Ammo". */
export function catName(cat: RowCategory, withOwner = false): string {
  const who = cat.key.match(WHO_SUFFIX)?.[1]
  const base = who ? cat.key.slice(0, -who.length - 1) : cat.key
  const name = CAT_NAMES[base]?.() ?? cat.key
  return withOwner && who ? t('{0}: {1}', who === 'lucia' ? t('Lucia') : t('Jason'), name) : name
}

const groupName = (g: string) => GROUP_NAMES[g]?.() ?? g

export type RowsState = {
  category: string
  search: string
  open: Set<string>
  picks: Map<string, Map<string, number | true>>
}

export const freshRows = (): RowsState => ({ category: '', search: '', open: new Set(), picks: new Map() })

const SHOWN = 8

function fill(edits: Record<string, unknown>, value: number): Record<string, unknown> {
  return JSON.parse(JSON.stringify(edits), (_, v) => v === '{value}' ? value : typeof v === 'string' ? v.replace('{value}', String(value)) : v)
}

/** Lists add up, objects merge, anything else is the later row's. */
function merge(into: Record<string, any>, more: Record<string, any>): Record<string, any> {
  for (const [k, v] of Object.entries(more)) {
    const have = into[k]
    if (Array.isArray(have) && Array.isArray(v)) into[k] = [...have, ...v.filter(x => !have.some(h => JSON.stringify(h) === JSON.stringify(x)))]
    else if (have && v && typeof have === 'object' && typeof v === 'object' && !Array.isArray(have) && !Array.isArray(v)) merge(have, v)
    else into[k] = v
  }
  return into
}

const pickName = (row: RowItem, pick: number | true) =>
  pick === true ? row.label : `${row.label}: ${pick.toLocaleString(getLanguage())}`

/** The pending steps for one category's picks: one merged step, or one per row for a separate category. */
export function stepsFor(cat: RowCategory, picks: Map<string, number | true> | undefined): [string, EditStep][] {
  if (!picks?.size) return []
  const chosen = cat.rows.flatMap(row => {
    const pick = picks.get(row.id)
    return pick === undefined ? [] : [[row, pick] as const]
  })
  const editsOf = (row: RowItem, pick: number | true) => pick === true ? JSON.parse(JSON.stringify(row.edits)) : fill(row.edits, pick)
  const name = catName(cat, true)
  if (cat.separate) return chosen.map(([row, pick]) => [`rows:${cat.key}:${row.id}`, { label: `${name}: ${pickName(row, pick)}`, edits: editsOf(row, pick) }])
  const edits: Record<string, any> = {}
  for (const [row, pick] of chosen) merge(edits, editsOf(row, pick))
  const label = chosen.length === 1 ? `${name}: ${pickName(chosen[0][0], chosen[0][1])}` : t('{0}: {1} changes', name, chosen.length)
  return [[`rows:${cat.key}`, { label, edits }]]
}

function matches(cat: RowCategory, row: RowItem, q: string): boolean {
  return !q || row.label.toLowerCase().includes(q) || !!row.help?.toLowerCase().includes(q) || catName(cat, true).toLowerCase().includes(q)
}

function rowHtml(cat: RowCategory, row: RowItem, pick: number | true | undefined, blocked: string, full: boolean): string {
  const id = `${esc(cat.key)}" data-row="${esc(row.id)}`
  const picked = pick !== undefined
  const disabled = row.locked || (full && !picked) ? ' disabled' : blocked
  const toggle = row.kind === 'toggle'
    ? `<button type="button" class="btn sm ${picked ? 'primary' : 'ghost'} se-pick" data-se="row-pick" data-cat="${id}" aria-pressed="${picked}"${row.done && !picked ? ' title="' + tx('Already done in this save') + '"' : ''}${disabled}>${picked ? tx('Selected') : row.done ? tx('Done') : tx('Select')}</button>`
    : `<button type="button" class="btn sm ${picked ? 'primary' : 'ghost'} se-pick" data-se="row-pick" data-cat="${id}" aria-pressed="${picked}"${disabled}>${picked ? tx('Selected') : tx('Select')}</button>`
  const shown = typeof pick === 'number' ? pick : row.value ?? 0
  const value = row.kind === 'value' ? `<span class="se-row-value">
      <input type="number" inputmode="${row.decimals ? 'decimal' : 'numeric'}" min="${row.min ?? 0}" max="${row.max ?? ''}" step="${row.decimals ? 'any' : '1'}"
        value="${esc(shown)}" data-se-row="${esc(row.id)}" data-cat="${esc(cat.key)}" aria-label="${esc(row.label)}"${disabled}>
      <select data-se-row-preset="${esc(row.id)}" data-cat="${esc(cat.key)}" aria-label="${tx('Preset for {0}', row.label)}"${disabled}>
        <option value="">${tx('Custom')}</option>
        ${(row.presets ?? (row.max != null ? [{ label: t('Max'), value: row.max }] : [])).map(p => `<option value="${p.value}"${shown === p.value ? ' selected' : ''}>${esc(t(p.label))}</option>`).join('')}
      </select>
    </span>` : ''
  return `<div class="se-row${picked ? ' picked' : ''}${row.done ? ' done' : ''}">
    ${toggle}
    <span class="se-row-text"><strong>${esc(row.label)}</strong>${row.help ? `<small>${esc(row.help)}</small>` : ''}${row.locked ? `<small class="se-row-locked">${esc(row.locked)}</small>` : ''}</span>
    ${value}
  </div>`
}

function catHtml(cat: RowCategory, rows: RowItem[], st: RowsState, disabled: string, all: boolean): string {
  const picks = st.picks.get(cat.key)
  const open = all || st.open.has(cat.key) || !!st.search
  const list = open ? rows : rows.slice(0, SHOWN)
  const every = cat.single || cat.limit != null ? [] : cat.rows.filter(r => r.kind === 'toggle' && !r.done && !r.locked)
  const full = cat.limit != null && (picks?.size ?? 0) >= cat.limit
  return `<section class="se-rowcat" aria-labelledby="se-rowcat-${esc(cat.key)}">
    <header>
      <h3 id="se-rowcat-${esc(cat.key)}">${esc(catName(cat, true))} <span class="se-count">${cat.rows.length}</span></h3>
      ${every.length > 1 ? `<button type="button" class="btn sm ghost" data-se="row-all" data-cat="${esc(cat.key)}"${disabled}>${every.every(r => picks?.has(r.id)) ? tx('Clear') : tx('Select all')}</button>` : ''}
    </header>
    ${cat.help ? `<p class="se-note">${esc(cat.help)}</p>` : ''}
    ${full ? `<p class="se-note se-row-locked">${cat.limit ? tx('All {0} free slots are picked.', cat.limit) : tx('No free outfit slots. Clear one under Saved outfits or in the game first.')}</p>` : ''}
    ${list.map(r => rowHtml(cat, r, picks?.get(r.id), disabled, full)).join('')}
    ${rows.length > list.length ? `<button type="button" class="se-more" data-se="row-more" data-cat="${esc(cat.key)}">${tx('Show all {0}', rows.length)}</button>` : ''}
  </section>`
}

export function renderRows(cats: RowCategory[] | undefined, st: RowsState, disabled: string): string {
  if (!cats?.length) return `<p class="save-empty">${tx('Reading the save…')}</p>`
  const q = st.search.trim().toLowerCase()
  const groups = [...new Set(cats.map(c => c.group))]
  const total = cats.reduce((n, c) => n + c.rows.length, 0)
  const picked = [...st.picks.values()].reduce((n, m) => n + m.size, 0)
  const nav = `<button type="button" class="se-rownav-item" aria-current="${st.category === ''}" data-se="row-cat" data-value="">
      <span>${tx('Everything')}</span><span class="se-count">${total.toLocaleString(getLanguage())}</span></button>`
    + groups.map(g => `<p class="se-rownav-group">${esc(groupName(g))}</p>` + cats.filter(c => c.group === g).map(c => {
      const n = st.picks.get(c.key)?.size ?? 0
      return `<button type="button" class="se-rownav-item" aria-current="${st.category === c.key}" data-se="row-cat" data-value="${esc(c.key)}">
        <span>${esc(catName(c))}</span><span class="se-count">${n ? `<b>${n}</b> / ` : ''}${c.rows.length}</span></button>`
    }).join('')).join('')
  const shown = cats.filter(c => !st.category || c.key === st.category)
    .map(c => [c, c.rows.filter(r => matches(c, r, q))] as const).filter(([, rows]) => rows.length)
  return `<p class="se-lead">${tx('Everything the editor can change, item by item. Select what you want, set amounts where there is a box, then review and save at the bottom.')}</p>
    <div class="se-rows">
      <nav class="se-rownav" aria-label="${tx('Categories')}">${nav}</nav>
      <div class="se-rowbody">
        <div class="se-toolbar">
          <label class="se-search"><input type="search" data-se-input="rows" value="${esc(st.search)}" placeholder="${tx('Search every item')}" aria-label="${tx('Search every item')}"></label>
          ${picked ? `<span class="runtime-tag">${tx('{0} selected', picked)}</span>` : ''}
        </div>
        ${shown.length ? shown.map(([c, rows]) => catHtml(c, rows, st, disabled, !!st.category)).join('') : `<p class="save-empty">${tx('Nothing matches that search.')}</p>`}
      </div>
    </div>`
}

/** Applies a click or an amount to the picks; returns the category whose step changed. */
export function pickRow(cats: RowCategory[], st: RowsState, catKey: string, rowId: string, value?: number | null): RowCategory | undefined {
  const cat = cats.find(c => c.key === catKey)
  const row = cat?.rows.find(r => r.id === rowId)
  if (!cat || !row || row.locked) return undefined
  const picks = st.picks.get(cat.key) ?? new Map<string, number | true>()
  if (cat.single && !picks.has(row.id)) picks.clear()
  if (cat.limit != null && !picks.has(row.id) && picks.size >= cat.limit && value !== null) return undefined
  if (value === undefined) {
    if (picks.has(row.id)) picks.delete(row.id)
    else picks.set(row.id, row.kind === 'value' ? clamp(row, row.max ?? row.value ?? 0) : true)
  } else if (value === null || !Number.isFinite(value)) {
    picks.delete(row.id)
  } else {
    picks.set(row.id, clamp(row, value))
  }
  st.picks.set(cat.key, picks)
  return cat
}

export function pickAll(cats: RowCategory[], st: RowsState, catKey: string): RowCategory | undefined {
  const cat = cats.find(c => c.key === catKey)
  if (!cat || cat.single || cat.limit != null) return undefined
  const every = cat.rows.filter(r => r.kind === 'toggle' && !r.done && !r.locked)
  const picks = st.picks.get(cat.key) ?? new Map<string, number | true>()
  const all = every.every(r => picks.has(r.id))
  for (const r of every) {
    if (all) picks.delete(r.id)
    else picks.set(r.id, true)
  }
  st.picks.set(cat.key, picks)
  return cat
}

function clamp(row: RowItem, v: number): number {
  const lo = row.min ?? 0
  const hi = row.max ?? Number.MAX_SAFE_INTEGER
  const n = row.decimals ? Math.round(v * 1000) / 1000 : Math.round(v)
  return Math.max(lo, Math.min(hi, n))
}
