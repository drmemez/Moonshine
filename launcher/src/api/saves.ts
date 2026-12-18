import { invoke } from '@tauri-apps/api/core'
import type { SaveSource } from '../types'

// All dates are Unix seconds. Labels come from the save itself and may be absent.
export interface CurrentSaves {
  dataDir: string
  path: string
  slots: number
  newest: number | null
  label: string | null
}

export interface SaveBackup {
  id: string
  path: string
  created: number
  slots: number
  reason: string
}

export interface SaveSlot {
  profile: string
  title: string
  name: string
}

export interface ImportPreview {
  source: string
  dataDir: string
  slots: number
  newest: number | null
  currentNewest: number | null
  older: boolean
  replacedSlots: SaveSlot[]
}

export interface ImportResult {
  slots: number
  files: number
  /** Null on a first import with no existing saves directory. */
  backupId: string | null
  message: string
}

export const currentSaves = (dataDir: string) =>
  invoke<CurrentSaves>('current_saves', { dataDir })

export const findSaves = (dataDir: string, extra: string | null = null) =>
  invoke<(SaveSource & { chosen: boolean })[]>('find_saves', { dataDir, extra })

export const previewSaveImport = (dataDir: string, source: string) =>
  invoke<ImportPreview>('preview_save_import', { dataDir, source })

/** Pass the confirmed preview unchanged. A changed comparison requires another review. */
export const importSaves = (preview: ImportPreview, label: string | null = null) =>
  invoke<ImportResult>('import_save_slots', { preview, label })

/** A backup taken while the game runs, before it moves its own story. */
export const backupSavesInGame = (dataDir: string) =>
  invoke<SaveBackup>('backup_saves_in_game', { dataDir })

export const backupSaves = (dataDir: string) =>
  invoke<SaveBackup>('backup_saves', { dataDir })

export const listSaveBackups = (dataDir: string) =>
  invoke<SaveBackup[]>('list_save_backups', { dataDir })

export const deleteSaveBackups = (dataDir: string, backupIds: string[]) =>
  invoke<SaveBackup[]>('delete_save_backups', { dataDir, backupIds })

/** Returns the undo backup ID, or null if there was no active tree. */
export const restoreSaves = (dataDir: string, backupId: string) =>
  invoke<string | null>('restore_saves', { dataDir, backupId })

export const openSavesFolder = (dataDir: string, backupId: string | null = null) =>
  invoke<void>('open_saves_folder', { dataDir, backupId })

export interface SaveProfile {
  id: string
  name: string
  created: number
  active: boolean
  slots: number
  newest: number | null
  label: string | null
}

export const listSaveProfiles = (dataDir: string) =>
  invoke<SaveProfile[]>('list_save_profiles', { dataDir })

export const createSaveProfile = (dataDir: string, name: string, copyCurrent: boolean) =>
  invoke<SaveProfile[]>('create_save_profile', { dataDir, name, copyCurrent })

export const renameSaveProfile = (dataDir: string, id: string, name: string) =>
  invoke<SaveProfile[]>('rename_save_profile', { dataDir, id, name })

export const switchSaveProfile = (dataDir: string, id: string) =>
  invoke<SaveProfile[]>('switch_save_profile', { dataDir, id })

export const removeSaveProfile = (dataDir: string, id: string) =>
  invoke<SaveProfile[]>('remove_save_profile', { dataDir, id })
