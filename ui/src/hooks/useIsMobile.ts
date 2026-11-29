// Ported from Sowel ui/src/hooks/useIsMobile.ts (Sowel commit 5da84dc1, UI 1.87.0). Added: a
// window with no `matchMedia` (the test environment) is not a phone.
import { useSyncExternalStore } from "react";

// 639 px on purpose, not lg: a tablet keeps the desktop content layouts (tiles, tables) while its chrome is mobile up to 1024 px (spec 196).
const query = "(max-width: 639px)";

function subscribe(callback: () => void): () => void {
  if (typeof window.matchMedia !== "function") return () => {};
  const mq = window.matchMedia(query);
  mq.addEventListener("change", callback);
  return () => mq.removeEventListener("change", callback);
}

function getSnapshot(): boolean {
  return typeof window.matchMedia === "function" && window.matchMedia(query).matches;
}

export function useIsMobile(): boolean {
  return useSyncExternalStore(subscribe, getSnapshot);
}
