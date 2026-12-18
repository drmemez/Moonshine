import { invoke } from '@tauri-apps/api/core'
import type { Config } from '../types'

export interface StoryHeader {
  formatVersion: number
  slot: string
  title: string
  savedAt: number
  percent: number | null
  index: number
  autosave: boolean
}

export interface StorySave extends StoryHeader {
  /** `<user>/<title>/<slot>` under the saves folder. */
  id: string
  version: number
  modified: number | null
}

export interface EditorStatus {
  keyReady: boolean
  keySource: string
  engine: { python: string; engine: boolean } | null
  engineError: string | null
}

export interface EditStep {
  action?: string
  label: string
  edits: Record<string, unknown>
}

export interface StepResult {
  label: string
  ok: boolean
  changes?: number
  log?: { what?: string; label?: string; from?: unknown; to?: unknown }[]
  error?: { code: string; detail?: string; part?: string; field?: string }
}

export interface AppliedEdits {
  results: StepResult[]
  changed: boolean
  backup: string | null
  save: StorySave | null
}

export interface EditPlan {
  steps: EditStep[]
  heldBack: Record<string, number>
}

export interface CatalogItem {
  id: string
  kind: string
  cat: string
  who: string[]
  name: string
  story: boolean
  edited: boolean
}

// The engine's read: each part may carry `problem` instead of data when this
// save does not hold it the way the engine expects.
export type SaveSummary = Record<string, any>

export const saveEditorStatus = (dataDir: string) =>
  invoke<EditorStatus>('save_editor_status', { dataDir })

export const fetchSaveKey = (dataDir: string) =>
  invoke<void>('save_editor_fetch_key', { dataDir })

export const loadSaveKey = (dataDir: string, path: string) =>
  invoke<void>('save_editor_load_key', { dataDir, path })

export const forgetSaveKey = (dataDir: string) =>
  invoke<void>('save_editor_forget_key', { dataDir })

export const listStorySaves = (dataDir: string) =>
  invoke<StorySave[]>('list_editable_saves', { dataDir })

export const readStorySave = (dataDir: string, id: string) =>
  invoke<SaveSummary>('read_save_for_edit', { dataDir, id })

export const saveEditorCatalog = (dataDir: string) =>
  invoke<{ items: CatalogItem[] }>('save_editor_catalog', { dataDir })

export const planSaveEdits = (dataDir: string, id: string, actions: string[], options: Record<string, unknown>) =>
  invoke<EditPlan>('plan_save_edits', { dataDir, id, actions, options })

export const applySaveEdits = (dataDir: string, id: string, steps: EditStep[]) =>
  invoke<AppliedEdits>('apply_save_edits', { dataDir, id, steps })

export const deleteStorySave = (dataDir: string, id: string) =>
  invoke<StorySave[]>('delete_story_save', { dataDir, id })

export const copySaveToSlot = (dataDir: string, id: string, target: string) =>
  invoke<StorySave[]>('copy_save_to_slot', { dataDir, id, target })

export interface StoryPoint {
  id: string
  title: string
  percent: number | null
  savedAt: number
  slot: string
  created: number
  /** Where the save stands in the story, once read with the save key. */
  chapter?: number
  upNext?: string
  done?: string[]
  unreadable?: string
  /** Added from a folder or zip rather than seen in this install. */
  imported: boolean
}

export interface StoryMission {
  id: string
  title: string
  chapter: number
  order: number
  optional: boolean
}

export interface StoryTimeline {
  points: StoryPoint[]
  missions: StoryMission[]
  needsKey: boolean
  /** Why the game's story could not be read from the game files. */
  storyError: string | null
  /** Points that are the active profile's own saves. */
  active: string[]
}

/** Records any story save not seen before, reads where each stands, and lists them. */
export const listStoryPoints = (dataDir: string, gameDir: string) =>
  invoke<StoryTimeline>('list_story_points', { dataDir, gameDir })

export interface StoryPosition {
  /** 0 is the prologue. */
  chapter: number
  upNext: string[]
  done: string[]
}

export interface StoryView {
  missions: StoryMission[]
  position: StoryPosition
  title: string
  percent: number | null
}

export interface StoryMoved {
  save: StorySave | null
  backup: string
  passed: string[]
  rebuilt: boolean
  position: StoryPosition
  title: string
  percent: number
  /** The mission whose start the player now loads in at. */
  placedAt: string | null
}

/** Where one save is in the story, with every mission of the game in play order. */
export const readSaveStory = (dataDir: string, gameDir: string, id: string) =>
  invoke<StoryView>('read_save_story', { dataDir, gameDir, id })

/** Makes `mission` the one up next in a save, or passes it when `skip`. */
export const setSaveStory = (dataDir: string, gameDir: string, id: string, mission: string, skip: boolean, sides: boolean) =>
  invoke<StoryMoved>('set_save_story', { dataDir, gameDir, id, mission, skip, sides })

/** A new profile with one save whose next mission is `mission`. */
export const newStorySave = (dataDir: string, gameDir: string, name: string, mission: string, sides: boolean) =>
  invoke<import('./saves').SaveProfile[]>('new_story_save', { dataDir, gameDir, name, mission, sides })

export const removeStoryPoint = (dataDir: string, id: string) =>
  invoke<StoryPoint[]>('remove_story_point', { dataDir, id })

export const importStoryPoints = (dataDir: string, path: string) =>
  invoke<number>('import_story_points', { dataDir, path })

export const startProfileFromPoint = (dataDir: string, id: string, name: string) =>
  invoke<import('./saves').SaveProfile[]>('start_profile_from_point', { dataDir, id, name })

export type SaveSection = { index: number; id: string; name: string | null; values: number; size: number }
export type ValueStep = string | number
export type SaveValue = { section: number; path: ValueStep[]; kind: 'number' | 'text' | 'bool' | 'null'; value: number | string | boolean | null }
export type ValuePage = { total: number; offset: number; rows: SaveValue[] }
export type ValueEdit = { section: number; path: ValueStep[]; value: string }
export type ValuesSaved = { save: StorySave | null; backup: string; changed: number }

export const listSaveSections = (dataDir: string, id: string) =>
  invoke<SaveSection[]>('list_save_sections', { dataDir, id })

export const findSaveValues = (dataDir: string, id: string, section: number | null, query: string, offset: number) =>
  invoke<ValuePage>('find_save_values', { dataDir, id, section, query, offset })

export const setSaveValues = (dataDir: string, id: string, edits: ValueEdit[]) =>
  invoke<ValuesSaved>('set_save_values', { dataDir, id, edits })

/** The running game, reached through ViceHook's control pipe. */
export interface GameLink {
  installed: boolean
  linkOn: boolean
  connected: boolean
  storyReady: boolean
  /** Story nodes running now, 8 hex digits each. */
  active: string[]
  busy: boolean
  problem?: string | null
}

export interface GameAnswer {
  ok: boolean
  lines: string[]
}

export const gameLinkStatus = (config: Config) =>
  invoke<GameLink>('live_story_status', { config })

export const installGameLink = (config: Config) =>
  invoke<GameLink>('live_story_install', { config })

export interface StoryStep {
  /** The flow node, 8 hex digits. */
  node: string
  title: string
  kind: string
  /** As the game's own list counts it: the prologue is chapter 1. */
  chapter: number
  order: number
  /** Starts the moment it comes on, so it has to be armed before the pass that leads to it. */
  selfStart: boolean
  /** Where the mission starts in the world, when known. */
  start?: [number, number, number] | null
}

/** The story steps the running game has finished, 8 hex digits each. */
export const finishedInGame = () => invoke<string[]>('live_story_finished')

/** Sends the map and mission-entry messages for passed steps; returns how many got them. */
export const revealInGame = (config: Config, missions: string[]) =>
  invoke<number>('live_story_reveal', { config, missions })

export const switchCharacterInGame = () => invoke<GameAnswer>('live_switch_character')

export const goToStartInGame = (title: string) => invoke<GameAnswer>('live_go_to_start', { title })

export type Lead = 'jason' | 'lucia'

/** Makes this lead the player, switching only when the other one is playing. */
/** Runs the story through every step from a mission just jumped to up to the next one. */
export const driveInGame = (config: Config, from: string, to: string) =>
  invoke<GameAnswer>('live_story_drive', { config, from, to })

export type MoveState = 'working' | 'done' | 'failed'
export type Progress = { state: MoveState; title: string; lines: string[]; at: number }
/** What a story move or restore is doing; the same text the panel in the game shows. */
export const moveProgress = () => invoke<Progress | null>('live_progress')
export const reportInGame = (config: Config, state: MoveState, title: string, line?: string) =>
  invoke<void>('live_report', { config, state, title, line: line ?? null }).catch(() => undefined)

export const setLeadInGame = (lead: Lead) => invoke<GameAnswer>('live_set_lead', { lead })

export const storySteps = () => invoke<StoryStep[]>('live_story_list')

export const storyTool = (what: 'status' | 'armed' | 'clear') =>
  invoke<GameAnswer>('live_story_tool', { what })

/** Passes each of these missions in the running game as soon as it is active; an empty list clears them. */
export const armInGame = (missions: string[]) =>
  invoke<GameAnswer>('live_story_arm', { missions })

export const passInGame = (mission: string) =>
  invoke<GameAnswer>('live_story_pass', { mission })

/** The game's own story jump to a mission. Without `anyway` it is refused while a mission runs. */
export const jumpInGame = (mission: string, anyway = false) =>
  invoke<GameAnswer>('live_story_jump', { mission, anyway })

/** Queues the game's own autosave. */
export const saveInGame = () => invoke<GameAnswer>('live_save_now')

/** The refusal live_story_jump and live_story_pass give while a mission runs. */
export const MISSION_RUNNING = 'A mission is running in the game.'
