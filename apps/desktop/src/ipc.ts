// The commands of the Rust side, with their types. See src-tauri/src/commands.rs.
import { invoke } from "@tauri-apps/api/core";

import type { AppError } from "./bindings/AppError";
import type { BackupSource } from "./bindings/BackupSource";
import type { BackupView } from "./bindings/BackupView";
import type { Browse } from "./bindings/Browse";
import type { BrowsersView } from "./bindings/BrowsersView";
import type { Changes } from "./bindings/Changes";
import type { CheckView } from "./bindings/CheckView";
import type { CodeView } from "./bindings/CodeView";
import type { Destination } from "./bindings/Destination";
import type { Draft } from "./bindings/Draft";
import type { Generated } from "./bindings/Generated";
import type { GeneratorOptions } from "./bindings/GeneratorOptions";
import type { Health } from "./bindings/Health";
import type { ItemView } from "./bindings/ItemView";
import type { KeyCheck } from "./bindings/KeyCheck";
import type { PastItem } from "./bindings/PastItem";
import type { PendingKey } from "./bindings/PendingKey";
import type { Preferences } from "./bindings/Preferences";
import type { Query } from "./bindings/Query";
import type { Report } from "./bindings/Report";
import type { Saved } from "./bindings/Saved";
import type { SetupPlaces } from "./bindings/SetupPlaces";
import type { SheetRisk } from "./bindings/SheetRisk";
import type { SnapshotView } from "./bindings/SnapshotView";
import type { Status } from "./bindings/Status";
import type { Strength } from "./bindings/Strength";
import type { VersionView } from "./bindings/VersionView";
import type { What } from "./bindings/What";

type Secret = { source: BackupSource; secret: string; recoveryKey: boolean };
type None = Record<never, never>;

type Commands = {
  status: [None, Status];
  touch: [None, null];
  start_page_again: [None, null];
  lock: [None, null];
  quit: [None, null];
  select_vault: [{ index: number }, null];
  forget_vault: [None, null];
  pick_vault: [None, boolean];
  start_setup: [None, null];
  setup_places: [{ name: string }, SetupPlaces];
  pick_setup_folder: [{ backups: boolean }, boolean];
  reset_setup_folder: [{ backups: boolean }, null];
  create: [{ name: string; password: string }, null];
  unlock: [{ password: string }, null];
  recover: [{ recoveryKey: string; newPassword: string }, null];
  pending_key: [None, PendingKey];
  check_key: [{ typed: string }, KeyCheck];
  confirm_key: [{ typed: string }, null];
  cancel_key: [None, null];
  save_recovery_sheet: [{ anyway: boolean }, [saved: boolean, risk: SheetRisk | null]];
  print_recovery_sheet: [None, null];
  move_vault: [None, boolean];
  remove_moved_file: [None, null];
  accept_older_file: [None, null];
  change_password: [{ current: string; new: string; mayBeKnown: boolean }, boolean];
  set_history_limit: [{ limit: number | null }, null];
  update_preferences: [{ preferences: Preferences }, null];
  fit_window: [{ size: [number, number] | null; solid: boolean }, boolean];
  health: [None, Health];
  destination: [None, Destination | null];
  browse: [{ query: Query }, Browse];
  item: [{ id: string; revision: number | null }, ItemView];
  reveal: [{ id: string; revision: number | null; field: number }, string];
  one_time_code: [{ id: string; revision: number | null }, CodeView];
  edit: [{ id: string }, Draft];
  save: [{ draft: Draft }, Saved];
  set_favourite: [{ id: string; favourite: boolean }, null];
  trash: [{ id: string }, null];
  untrash: [{ id: string }, null];
  delete_forever: [{ id: string; password: string; forget: boolean }, null];
  history: [{ id: string }, VersionView[]];
  restore_version: [{ id: string; revision: number }, null];
  create_folder: [{ name: string; parent: string | null }, string];
  rename_folder: [{ id: string; name: string }, null];
  delete_folder: [{ id: string }, null];
  generate: [{ options: GeneratorOptions }, Generated];
  strength: [{ password: string }, Strength];
  copy_field: [{ id: string; revision: number | null; field: number }, number | null];
  copy_item: [{ id: string; what: What }, number | null];
  copy_text: [{ text: string }, number | null];
  open_website: [{ id: string; index: number }, null];
  take_snapshot: [{ note: string }, null];
  snapshots: [None, SnapshotView[]];
  snapshot_changes: [{ sequence: number }, Changes];
  snapshot_items: [{ sequence: number }, PastItem[]];
  bring_back: [{ sequence: number; id: string }, string];
  check_history: [None, CheckView];
  add_place: [None, boolean];
  remove_place: [{ index: number }, null];
  reset_place: [{ index: number }, null];
  dismiss_warning: [{ index: number }, null];
  show_place: [{ index: number }, null];
  backups: [None, BackupView[]];
  pick_backup: [None, boolean];
  picked_snapshots: [None, SnapshotView[]];
  test_backup: [Secret, Report];
  restore_backup: [Secret, Report];
  show_vault: [None, null];
  browsers: [None, BrowsersView];
  set_browser: [{ id: string; on: boolean }, null];
  allow_browser: [{ code: string }, null];
  refuse_browser: [None, null];
  make_login: [{ number: number; title: string; username: string; password: string }, null];
  use_here: [{ number: number }, null];
  dismiss_wish: [{ number: number }, null];
  remove_browser: [{ id: string }, null];
};

/** Runs a command. It rejects with an `AppError`. */
export function call<K extends keyof Commands>(
  name: K,
  ...args: None extends Commands[K][0] ? [] : [Commands[K][0]]
): Promise<Commands[K][1]> {
  return invoke(name, args[0] ?? {});
}

export function asError(error: unknown): AppError {
  if (error && typeof error === "object" && "message" in error && "code" in error) {
    return error as AppError;
  }
  // Nothing of the cause is shown, because it could hold what the user typed.
  return { code: "other", message: "Something went wrong. Try again.", wait: null };
}

let changing: Promise<unknown> = Promise.resolve();

/** Changes some settings and keeps the others. One at a time, so that quick changes don't undo each other. */
export function changePreferences(part: Partial<Preferences>): Promise<void> {
  const change = async () => {
    const { preferences } = await call("status");
    await call("update_preferences", { preferences: { ...preferences, ...part } });
  };
  const done = changing.then(change, change);
  changing = done;
  return done;
}
