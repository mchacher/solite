// Ported from Sowel ui/src/lib/settings-tab.ts (Sowel commit ac08a331), spec 068. Cut to the two
// tabs Solite has (General, System); there are no roles, so no `isAdmin`.
export type SettingsTab = "general" | "system";

/**
 * Which tab a fresh Settings page opens on.
 *
 * `?tab=` is an entry point, not synced state: it decides the initial tab and is never written
 * back on click. An unknown or empty value opens General.
 */
export function initialSettingsTab(param: string | null): SettingsTab {
  return param === "system" ? "system" : "general";
}

/**
 * Where the Settings tab bar must scroll so a tab shows in full, or `null` when it already does.
 * Only the bar moves: `scrollIntoView` would also scroll the page's `<main>`.
 *
 * `itemLeft` is the tab's offset inside the bar's content, padding included; `pad` keeps the tab
 * clear of the bar's side padding.
 */
export function revealScrollLeft(
  scrollLeft: number,
  viewWidth: number,
  itemLeft: number,
  itemWidth: number,
  pad: number,
): number | null {
  if (itemLeft - pad < scrollLeft) return Math.max(0, itemLeft - pad);
  if (itemLeft + itemWidth + pad > scrollLeft + viewWidth) {
    return itemLeft + itemWidth + pad - viewWidth;
  }
  return null;
}
