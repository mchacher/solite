import { describe, expect, it } from "vitest";
import {
  ADMIN_NAV_ITEMS,
  adminPageFromHash,
  detailIdFromHash,
  detailOriginFromHash,
  groupAdminNavItems,
  hashForDetail,
  isAdministrationPage,
  visibleAdminNavItems,
} from "./admin-nav-items";

describe("admin-nav-items addresses (spec 030, R1)", () => {
  it("reads the id of an equipment's and a device's page, and the list stays marked", () => {
    expect(detailIdFromHash("#/equipments/abc-1", "equipments")).toBe("abc-1");
    expect(detailIdFromHash("#/devices/dev%2F1", "devices")).toBe("dev/1");
    expect(adminPageFromHash("#/equipments/abc-1")).toBe("equipments");
    expect(adminPageFromHash("#/devices/dev-1")).toBe("devices");
    expect(hashForDetail("devices", "dev/1")).toBe("#/devices/dev%2F1");
  });

  it("carries the page a link came from, and the id ignores that query", () => {
    const hash = hashForDetail("equipments", "abc-1", "dashboard");
    expect(hash).toBe("#/equipments/abc-1?from=dashboard");
    expect(detailIdFromHash(hash, "equipments")).toBe("abc-1");
    expect(detailOriginFromHash(hash)).toBe("dashboard");
    expect(detailOriginFromHash("#/equipments/abc-1")).toBeNull();
    expect(adminPageFromHash(hash)).toBe("equipments");
  });

  it("gives no id for a malformed escape or an empty id, and the page is still the list's", () => {
    for (const [hash, list] of [
      ["#/equipments/%", "equipments"],
      ["#/equipments/", "equipments"],
      ["#/devices/%", "devices"],
      ["#/devices/", "devices"],
    ] as const) {
      expect(detailIdFromHash(hash, list)).toBeNull();
      expect(adminPageFromHash(hash)).toBe(list);
    }
  });

  it("does not read an id from the other addresses, and keeps the others as before", () => {
    expect(detailIdFromHash("#/equipments", "equipments")).toBeNull();
    expect(detailIdFromHash("#/devices/x", "equipments")).toBeNull();
    expect(adminPageFromHash("#/equipments")).toBe("equipments");
    expect(adminPageFromHash("#/devices")).toBe("devices");
    expect(adminPageFromHash("#/zone/x")).toBeNull();
    expect(adminPageFromHash("#/house")).toBe("house");
    expect(adminPageFromHash("#/sowel")).toBe("sowel");
    expect(adminPageFromHash("#/version")).toBe("version");
    expect(adminPageFromHash("#/resources")).toBe("resources");
    expect(adminPageFromHash("#/settings")).toBe("settings");
    expect(adminPageFromHash("#/settings?tab=security")).toBe("settings");
    expect(adminPageFromHash("#/users")).toBe("users");
    expect(adminPageFromHash("#/plugins")).toBe("plugins");
    expect(adminPageFromHash("#/modes")).toBe("modes");
    expect(adminPageFromHash("#/backup")).toBe("backup");
  });

  it("opens the dashboard for an empty or bare address and #/dashboard, a room for #/zone/ (spec 075)", () => {
    for (const hash of [
      "",
      "#",
      "#/",
      "#/dashboard",
      "#/dashboard?x=1",
      "#/nowhere",
      "#/discovery",
      "#/discovery/solite",
    ]) {
      expect(adminPageFromHash(hash)).toBe("dashboard");
    }
    expect(adminPageFromHash("#/zone/garage")).toBeNull();
    expect(adminPageFromHash("#/zone/%")).toBeNull();
  });

  it("ignores a page's own ?query", () => {
    expect(adminPageFromHash("#/version?x=1")).toBe("version");
  });

  it("groups the items as Sowel's, Energy absent, Modes and Settings out of the list", () => {
    expect(groupAdminNavItems().map((g) => [g.id, g.items.map((i) => i.page)])).toEqual([
      ["property", ["house", "zones", "equipments", "devices"]],
      ["connections", ["plugins", "sowel"]],
      ["system", ["users", "version", "resources", "backup"]],
    ]);
    expect(ADMIN_NAV_ITEMS.map((i) => i.page)).not.toContain("modes");
  });

  it("gives a standard user Topology and Equipments only, and My account is no administration page (spec 077)", () => {
    expect(visibleAdminNavItems(false).map((i) => i.page)).toEqual(["zones", "equipments"]);
    expect(visibleAdminNavItems(true)).toEqual(ADMIN_NAV_ITEMS);
    expect(isAdministrationPage("users")).toBe(true);
    expect(isAdministrationPage("settings")).toBe(false);
    expect(isAdministrationPage("modes")).toBe(false);
    expect(isAdministrationPage("dashboard")).toBe(false);
    expect(isAdministrationPage(null)).toBe(false);
  });
});
