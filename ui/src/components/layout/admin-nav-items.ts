// Ported from Sowel ui/src/components/layout/admin-nav-items.ts (Sowel UI 1.92.0, spec 220): the
// four captioned groups, cut to the items the box has (the Energy group and the pages of features
// the box lacks are absent; decision D100). Solite's own items stand in Sowel's groups: Discovery
// and Sowel under Connections, Resources under System. `to` is a hash (Solite has no router) and
// `page` the page it shows; `adminOnly` is cut (every Solite user is an administrator until J4).
// Modes is no longer an administration item (spec 073): it sits on top of the sidebar, as Sowel's.
// The addresses of an equipment's page (`#/equipments/<id>`) and a device's page
// (`#/devices/<id>`) keep their list marked in the sidebar (spec 030).
import {
  Box,
  CircleArrowUp,
  DatabaseBackup,
  Gauge,
  House,
  Layers,
  Link2,
  Map,
  Package,
  Radar,
  Radio,
  type LucideIcon,
} from "lucide-react";

/** The administration pages, as `App` shows them. */
export type AdminPage =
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
  | "backup";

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
}

/** Single source of truth for the Administration navigation, rendered by the sidebar and the drawer. */
export const ADMIN_NAV_ITEMS: AdminNavItem[] = [
  { to: "#/house", page: "house", labelKey: "nav.house", icon: House, group: "property" },
  { to: "#/zones", page: "zones", labelKey: "nav.zones", icon: Map, group: "property" },
  {
    to: "#/equipments",
    page: "equipments",
    labelKey: "nav.equipments",
    icon: Box,
    group: "property",
  },
  { to: "#/devices", page: "devices", labelKey: "nav.devices", icon: Radio, group: "property" },
  {
    to: "#/discovery/solite",
    page: "discovery",
    labelKey: "nav.discovery",
    icon: Radar,
    group: "connections",
  },
  {
    to: "#/plugins",
    page: "plugins",
    labelKey: "nav.plugins",
    icon: Package,
    group: "connections",
  },
  { to: "#/sowel", page: "sowel", labelKey: "nav.sowel", icon: Link2, group: "connections" },
  {
    to: "#/version",
    page: "version",
    labelKey: "nav.version",
    icon: CircleArrowUp,
    group: "system",
  },
  { to: "#/resources", page: "resources", labelKey: "nav.resources", icon: Gauge, group: "system" },
  { to: "#/backup", page: "backup", labelKey: "nav.backup", icon: DatabaseBackup, group: "system" },
];

/** Modes: on top of the sidebar, under Maison, as Sowel's (spec 073, R1). */
export const MODES_NAV_ITEM = {
  to: "#/modes",
  page: "modes" as const,
  labelKey: "nav.modes",
  icon: Layers,
};

/** Every page that has a label (the top bar names the page from it). */
export const PAGE_LABELS: { to: string; page: AdminPage; labelKey: string }[] = [
  MODES_NAV_ITEM,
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

/**
 * The address an old link lands on (spec 073, R4): `#/settings` and `?tab=general` Logement,
 * `?tab=system` Version; `null` for any other address.
 */
export function legacyRedirect(hash: string): string | null {
  const [address, query] = hash.split("?");
  if (address !== "#/settings") return null;
  return new URLSearchParams(query ?? "").get("tab") === "system" ? "#/version" : "#/house";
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
    id = decodeURIComponent(hash.slice(prefix.length));
  } catch {
    return null;
  }
  return id === "" ? null : id;
}

/** The address of an equipment's or a device's page. */
export function hashForDetail(list: DetailList, id: string): string {
  return `#/${list}/${encodeURIComponent(id)}`;
}

/** The administration page a hash shows, `null` for a room page. */
export function adminPageFromHash(hash: string): AdminPage | null {
  if (hash === "#/discovery" || hash.startsWith("#/discovery/")) return "discovery";
  if (hash.startsWith("#/equipments/")) return "equipments";
  if (hash.startsWith("#/devices/")) return "devices";
  // A page's own `?query` is not part of its address.
  const address = hash.split("?")[0];
  return PAGE_LABELS.find((item) => item.to === address)?.page ?? null;
}
