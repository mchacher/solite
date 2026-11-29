// Ported from Sowel ui/src/components/layout/admin-nav-items.ts (Sowel commit 5da84dc1, UI 1.87.0).
// Cut to Devices, Equipments and Topology (Settings added, spec 026); Solite's "Discovery" stands in the place of Sowel's
// "Integrations" entry (spec 019, R1). `to` is a hash (Solite has no router) and `page` the page it
// shows; `adminOnly` is cut (every Solite user is an administrator until J4). Added (spec 030): the
// addresses of an equipment's page (`#/equipments/<id>`) and a device's page (`#/devices/<id>`),
// which keep their list marked in the sidebar. Added (spec 042, R5.4): Sowel's "Plugins" entry
// (`nav.plugins`, icon `Package`) after Discovery, for the script recipes. Added (spec 068): Sowel's
// "Backup" entry (`nav.backup`, icon `DatabaseBackup`) after Plugins, and `?tab=` ignored when a
// page is looked up. Cut from Sowel's list: Calendar, Integrations, the publishers and Logs (not in
// Solite).
import {
  DatabaseBackup,
  Box,
  Layers,
  Map,
  Package,
  Radar,
  Radio,
  Settings,
  type LucideIcon,
} from "lucide-react";

/** The administration pages, as `App` shows them. */
export type AdminPage =
  "devices" | "equipments" | "zones" | "modes" | "discovery" | "plugins" | "backup" | "settings";

export interface AdminNavItem {
  to: string;
  page: AdminPage;
  labelKey: string;
  icon: LucideIcon;
}

/** Single source of truth for the Administration navigation, rendered by the sidebar and the drawer. */
export const ADMIN_NAV_ITEMS: AdminNavItem[] = [
  { to: "#/devices", page: "devices", labelKey: "nav.devices", icon: Radio },
  { to: "#/equipments", page: "equipments", labelKey: "nav.equipments", icon: Box },
  { to: "#/zones", page: "zones", labelKey: "nav.zones", icon: Map },
  { to: "#/modes", page: "modes", labelKey: "nav.modes", icon: Layers },
  { to: "#/discovery/solite", page: "discovery", labelKey: "nav.discovery", icon: Radar },
  { to: "#/plugins", page: "plugins", labelKey: "nav.plugins", icon: Package },
  { to: "#/backup", page: "backup", labelKey: "nav.backup", icon: DatabaseBackup },
  { to: "#/settings", page: "settings", labelKey: "nav.settings", icon: Settings },
];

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
  // `#/settings?tab=system`: the query is the page's own (spec 068).
  const address = hash.split("?")[0];
  return ADMIN_NAV_ITEMS.find((item) => item.to === address)?.page ?? null;
}
