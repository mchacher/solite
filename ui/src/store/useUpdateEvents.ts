// Sowel's `system.update.*` events (spec 065) as the box sends them over the live stream, and the
// state of the update's interface (spec 068): the version read, an update in progress, its failure.
// Mirrors Sowel's `useWebSocket` fields `updateAvailable`, `updateInProgress` and `updateFailure`.
import { create } from "zustand";
import { getSystemVersion, type VersionInfo } from "../api";

/** Why the last update or restart stopped (Sowel's `UpdateFailure`). */
export interface UpdateFailure {
  message: string;
  operation: "update" | "restart";
}

interface UpdateEventsState {
  /** The last `system.update.progress` message, `null` before one. */
  progress: string | null;
  /** The last `system.update.error` text, `null` when none (cleared when a new update starts). */
  error: string | null;
  /** The version of the last `system.update.available`, `null` before one. */
  available: string | null;
  /** `GET /system/version`, kept up to date by the badge's check and the available events. */
  version: VersionInfo | null;
  /** Why the last read of `GET /system/version` failed, `null` when it did not (or none yet). */
  versionError: string | null;
  /** The update overlay shows while this is true. */
  inProgress: boolean;
  /** What the overlay says: an update or a restart. */
  operation: "update" | "restart";
  failure: UpdateFailure | null;
  clear: () => void;
  setVersion: (version: VersionInfo | null) => void;
  /** Opens the overlay (the Update click, a `.sup` upload, the Restart). */
  begin: (operation?: "update" | "restart") => void;
  /** Closes the overlay with no failure (a refused request). */
  abort: () => void;
  /** Close on the failed overlay: the failure and the progress go. */
  dismissFailure: () => void;
  setFailure: (failure: UpdateFailure) => void;
}

export const useUpdateEvents = create<UpdateEventsState>((set) => ({
  progress: null,
  error: null,
  available: null,
  version: null,
  versionError: null,
  inProgress: false,
  operation: "update",
  failure: null,
  clear: () => set({ progress: null, error: null }),
  setVersion: (version) => set({ version }),
  begin: (operation = "update") =>
    set({ inProgress: true, operation, failure: null, progress: null, error: null }),
  abort: () => set({ inProgress: false }),
  dismissFailure: () => set({ failure: null, inProgress: false, error: null, progress: null }),
  setFailure: (failure) =>
    set({ failure, inProgress: false, error: failure.message, progress: null }),
}));

/** An installable release is available: the pill, the dot and the red button follow this. */
export function selectUpdateAvailable(s: { version: VersionInfo | null }): boolean {
  return s.version !== null && s.version.updateAvailable && s.version.latest !== null;
}

let reading: Promise<void> | null = null;

/**
 * Reads `GET /system/version` into the store; two callers at once share one request. A box that
 * cannot be read leaves the store as it was (no badge, no pill, no dot).
 */
export function refreshVersion(): Promise<void> {
  reading ??= getSystemVersion()
    .then((info) => useUpdateEvents.setState({ version: info, versionError: null }))
    .catch((err: unknown) =>
      useUpdateEvents.setState({ versionError: err instanceof Error ? err.message : String(err) }),
    )
    .finally(() => {
      reading = null;
    });
  return reading;
}
