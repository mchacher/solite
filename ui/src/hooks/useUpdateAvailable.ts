// Ported from Sowel ui/src/hooks/useUpdateAvailable.ts (Sowel commit ac08a331), spec 068. The
// state is `useUpdateEvents` (Sowel's `useWebSocket.updateAvailable`); a release the box cannot
// install directly from this version is not "available" (`updateAvailable` is false for it).
import { useEffect } from "react";
import { useAuth } from "../store/useAuth";
import { refreshVersion, selectUpdateAvailable, useUpdateEvents } from "../store/useUpdateEvents";

/**
 * Returns true when an installable update is available.
 *
 * Strategy: one read at mount (covers a user who opens the UI long after a release was found),
 * then the live stream's `system.update.available` keeps the store current.
 */
export function useUpdateAvailable(): boolean {
  // Spec 077: the update is the administrator's business, as Sowel's pill and dots: a standard
  // user's interface does not read the version and shows no pill.
  const isAdmin = useAuth((s) => s.user?.role === "admin");
  const available = useUpdateEvents(selectUpdateAvailable);
  const read = useUpdateEvents((s) => s.version !== null);

  useEffect(() => {
    if (isAdmin && !read) void refreshVersion();
  }, [isAdmin, read]);

  return isAdmin && available;
}
