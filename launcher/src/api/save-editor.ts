import { invoke } from '@tauri-apps/api/core'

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
  /** Points that are the active profile's own saves. */
  active: string[]
}

/** Records any story save not seen before, reads where each stands, and lists them. */
export const listStoryPoints = (dataDir: string) =>
  invoke<StoryTimeline>('list_story_points', { dataDir })

export const removeStoryPoint = (dataDir: string, id: string) =>
  invoke<StoryPoint[]>('remove_story_point', { dataDir, id })

export const importStoryPoints = (dataDir: string, path: string) =>
  invoke<number>('import_story_points', { dataDir, path })

export const startProfileFromPoint = (dataDir: string, id: string, name: string) =>
  invoke<import('./saves').SaveProfile[]>('start_profile_from_point', { dataDir, id, name })
