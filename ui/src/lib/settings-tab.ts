// Ported from Sowel ui/src/lib/settings-tab.ts (Sowel commit e706a146, spec 220). Cuts: the
// Notifications tab (the box has none) and `revealScrollLeft` (two tabs never overflow). Changed:
// `LEGACY_ADMIN_TABS` names the pages the box has (Solite has no Contract or Solar page: those
// tabs stay on My account), and `tabFromHash` reads `?tab=` from a hash address (no router).
/** The tabs of My account: every role sees both. */
export type AccountTab = "profile" | "security";

const ACCOUNT_TABS: readonly AccountTab[] = ["profile", "security"];

/** The `tab` parameter of a hash address (`#/settings?tab=system`), `null` when there is none. */
export function tabFromHash(hash: string): string | null {
  return new URLSearchParams(hash.split("?")[1] ?? "").get("tab");
}

/**
 * Which tab a fresh My account page opens on. `?tab=` is an entry point, not synced state: it
 * decides the initial tab and is never written back on click.
 */
export function initialAccountTab(param: string | null): AccountTab {
  if (param !== null && (ACCOUNT_TABS as readonly string[]).includes(param)) {
    return param as AccountTab;
  }
  return "profile";
}

/** Where each old admin tab of Settings went (Sowel's spec 220; `system` is Solite's, spec 073). */
const LEGACY_ADMIN_TABS: Record<string, string> = {
  general: "#/house",
  system: "#/version",
  admin: "#/users",
};

/**
 * The page an old `#/settings?tab=` link must open now, or `null` to stay on My account. A standard
 * user never saw those tabs (they fell back to Account), so a bookmark of theirs stays here
 * instead of bouncing off an admin address.
 */
export function legacySettingsTarget(param: string | null, isAdmin: boolean): string | null {
  if (!isAdmin || param === null) return null;
  return LEGACY_ADMIN_TABS[param] ?? null;
}
