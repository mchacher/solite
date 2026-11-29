// Ported from Sowel ui/src/hooks/useUpdateAvailable.ts (Sowel commit ac08a331), spec 068. The
// state is `useUpdateEvents` (Sowel's `useWebSocket.updateAvailable`); a release the box cannot
// install directly from this version is not "available" (`updateAvailable` is false for it).
import { useEffect } from "react";
import { refreshVersion, selectUpdateAvailable, useUpdateEvents } from "../store/useUpdateEvents";

/**
 * Returns true when an installable update is available.
 *
 * Strategy: one read at mount (covers a user who opens the UI long after a release was found),
 * then the live stream's `system.update.available` keeps the store current.
 */
export function useUpdateAvailable(): boolean {
  const available = useUpdateEvents(selectUpdateAvailable);
  const read = useUpdateEvents((s) => s.version !== null);

  useEffect(() => {
    if (!read) void refreshVersion();
  }, [read]);

  return available;
}
