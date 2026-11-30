// Ported from Sowel ui/src/components/layout/admin-nav-items.ts (Sowel UI 1.92.0, spec 220): the
// four captioned groups, cut to the items the box has (the Energy group and the pages of features
// the box lacks are absent; decision D100). Solite's own items stand in Sowel's groups: Discovery
// and Sowel under Connections, Resources under System. `to` is a hash (Solite has no router) and
// `page` the page it shows; `adminOnly` (spec 077) is Sowel's: Topology and Equipments stay for a
// standard user, the rest is the administrator's. Users is Sowel's System item; Sowel's Settings
// entry (My account, `CircleUser`) sits under the Administration block, above Log out.
// Modes is no longer an administration item (spec 073): it sits on top of the sidebar, as Sowel's.
// The dashboard (spec 075) is the home page, `#/dashboard`, and the page of an empty address
// (Sowel's wildcard redirect to `/dashboard`): its entry is on top of the sidebar, as Sowel's.
// The addresses of an equipment's page (`#/equipments/<id>`) and a device's page
// (`#/devices/<id>`) keep their list marked in the sidebar (spec 030).
import {
  Box,
  CircleArrowUp,
  CircleUser,
  DatabaseBackup,
  Gauge,
  House,
  Layers,
  LayoutDashboard,
  Link2,
  Map,
  Package,
  Radar,
  Radio,
  Users,
  type LucideIcon,
} from "lucide-react";

/** The administration pages, as `App` shows them. */
export type AdminPage =
  | "dashboard"
  | "house"
  | "devices"
  | "equipments"
  | "zones"
  | "modes"
  | "discovery"
  | "plugins"
  | "sowel"
  | "version"
  | "resources"
  | "backup"
  | "users"
  | "settings";

/** The groups of the Administration block, in display order (Sowel's `nav.group.*`, minus Energy). */
export type AdminNavGroup = "property" | "connections" | "system";

export const ADMIN_NAV_GROUPS: { id: AdminNavGroup; labelKey: string }[] = [
  { id: "property", labelKey: "nav.group.property" },
  { id: "connections", labelKey: "nav.group.connections" },
  { id: "system", labelKey: "nav.group.system" },
];

export interface AdminNavItem {
  to: string;
  page: AdminPage;
  labelKey: string;
  icon: LucideIcon;
  group: AdminNavGroup;
  /** Mirrors the `AdminRoute` gating in `App`: a standard user keeps Topology and Equipments. */
  adminOnly: boolean;
}

/** Single source of truth for the Administration navigation, rendered by the sidebar and the drawer. */
export const ADMIN_NAV_ITEMS: AdminNavItem[] = [
  {
    to: "#/house",
    page: "house",
    labelKey: "nav.house",
    icon: House,
    group: "property",
    adminOnly: true,
  },
  {
    to: "#/zones",
    page: "zones",
    labelKey: "nav.zones",
    icon: Map,
    group: "property",
    adminOnly: false,
  },
  {
    to: "#/equipments",
    page: "equipments",
    labelKey: "nav.equipments",
    icon: Box,
    group: "property",
    adminOnly: false,
  },
  {
    to: "#/devices",
    page: "devices",
    labelKey: "nav.devices",
    icon: Radio,
    group: "property",
    adminOnly: true,
  },
  {
    to: "#/discovery/solite",
    page: "discovery",
    labelKey: "nav.discovery",
    icon: Radar,
    group: "connections",
    adminOnly: true,
  },
  {
    to: "#/plugins",
    page: "plugins",
    labelKey: "nav.plugins",
    icon: Package,
    group: "connections",
    adminOnly: true,
  },
  {
    to: "#/sowel",
    page: "sowel",
    labelKey: "nav.sowel",
    icon: Link2,
    group: "connections",
    adminOnly: true,
  },
  // Sowel's System group starts with Users, then Version and Backup (Resources is Solite's).
  {
    to: "#/users",
    page: "users",
    labelKey: "nav.users",
    icon: Users,
    group: "system",
    adminOnly: true,
  },
  {
    to: "#/version",
    page: "version",
    labelKey: "nav.version",
    icon: CircleArrowUp,
    group: "system",
    adminOnly: true,
  },
  {
    to: "#/resources",
    page: "resources",
    labelKey: "nav.resources",
    icon: Gauge,
    group: "system",
    adminOnly: true,
  },
  {
    to: "#/backup",
    page: "backup",
    labelKey: "nav.backup",
    icon: DatabaseBackup,
    group: "system",
    adminOnly: true,
  },
];

/** Items a given user may navigate to: every one for an administrator, the others' for a standard user. */
export function visibleAdminNavItems(isAdmin: boolean): AdminNavItem[] {
  return isAdmin ? ADMIN_NAV_ITEMS : ADMIN_NAV_ITEMS.filter((item) => !item.adminOnly);
}

/** Whether a page is one of the Administration block's (not the dashboard, Modes or My account). */
export function isAdministrationPage(page: AdminPage | null): boolean {
  return page !== null && ADMIN_NAV_ITEMS.some((item) => item.page === page);
}

/** Sowel's Settings entry (spec 220): My account, for every role, under the Administration block. */
export const SETTINGS_NAV_ITEM = {
  to: "#/settings",
  page: "settings" as const,
  labelKey: "nav.settings",
  icon: CircleUser,
};

/** The dashboard: the first entry of the sidebar, above Maison, as Sowel's (spec 075). */
export const DASHBOARD_NAV_ITEM = {
  to: "#/dashboard",
  page: "dashboard" as const,
  labelKey: "nav.dashboard",
  icon: LayoutDashboard,
};

/** Modes: on top of the sidebar, under Maison, as Sowel's (spec 073, R1). */
export const MODES_NAV_ITEM = {
  to: "#/modes",
  page: "modes" as const,
  labelKey: "nav.modes",
  icon: Layers,
};

/** Every page that has a label (the top bar names the page from it). */
export const PAGE_LABELS: { to: string; page: AdminPage; labelKey: string }[] = [
  DASHBOARD_NAV_ITEM,
  MODES_NAV_ITEM,
  SETTINGS_NAV_ITEM,
  ...ADMIN_NAV_ITEMS,
];

/** The administration items under their group captions, groups in display order. */
export function groupAdminNavItems(
  items: AdminNavItem[] = ADMIN_NAV_ITEMS,
): { id: AdminNavGroup; labelKey: string; items: AdminNavItem[] }[] {
  return ADMIN_NAV_GROUPS.map((g) => ({
    ...g,
    items: items.filter((item) => item.group === g.id),
  })).filter((g) => g.items.length > 0);
}

/** The lists that have a page per item: `#/<list>/<id>`. */
export type DetailList = "equipments" | "devices";

/**
 * The id of the item a detail address carries (`#/equipments/<id>`, `#/devices/<id>`), `null` for
 * anything else, an empty id or a malformed escape (`#/devices/%`): the list is shown then.
 */
export function detailIdFromHash(hash: string, list: DetailList): string | null {
  const prefix = `#/${list}/`;
  if (!hash.startsWith(prefix)) return null;
  let id: string;
  try {
    // An id never holds a `?` (it is escaped): what follows one is the address's query.
    id = decodeURIComponent(hash.slice(prefix.length).split("?")[0]);
  } catch {
    return null;
  }
  return id === "" ? null : id;
}

/**
 * The address of an equipment's or a device's page. `from` names the page the link is on when the
 * page's Back must return there (Sowel's `equipmentLinkState`: the dashboard's tiles).
 */
export function hashForDetail(list: DetailList, id: string, from?: "dashboard"): string {
  return `#/${list}/${encodeURIComponent(id)}${from ? `?from=${from}` : ""}`;
}

/** The page an equipment's address says it was opened from (`?from=dashboard`), else `null`. */
export function detailOriginFromHash(hash: string): "dashboard" | null {
  if (!hash.startsWith("#/equipments/")) return null;
  const query = hash.split("?")[1] ?? "";
  return new URLSearchParams(query).get("from") === "dashboard" ? "dashboard" : null;
}

/**
 * The page a hash shows, `null` for a room's page (`#/zone/<id>`). An empty or bare address
 * (`""`, `#`, `#/`), `#/dashboard` and any address that names nothing show the dashboard (Sowel's
 * wildcard redirects to `/dashboard`); `#/settings` is My account (spec 077).
 */
export function adminPageFromHash(hash: string): AdminPage | null {
  if (hash.startsWith("#/zone/")) return null;
  if (hash === "#/discovery" || hash.startsWith("#/discovery/")) return "discovery";
  if (hash.startsWith("#/equipments/")) return "equipments";
  if (hash.startsWith("#/devices/")) return "devices";
  // A page's own `?query` is not part of its address.
  const address = hash.split("?")[0];
  return PAGE_LABELS.find((item) => item.to === address)?.page ?? "dashboard";
}
