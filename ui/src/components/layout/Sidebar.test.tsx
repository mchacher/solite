import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/preact";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { flattenZones } from "../../zones";
import { asStandardUser, mockApi, resetStores, storeSession, zone } from "../../test-utils";
import { useAuth } from "../../store/useAuth";
import { resetRecipeUpdates } from "./useRecipeUpdates";
import { MobileDrawer, Sidebar, type Page } from "./Sidebar";

const flat = flattenZones([
  zone("root", "Home", [zone("garage", "Garage", [], "root"), zone("house", "House", [], "root")]),
]);

beforeEach(() => {
  window.location.hash = "";
});
afterEach(() => {
  cleanup();
  resetStores();
  resetRecipeUpdates();
  vi.unstubAllGlobals();
});

const show = (page: Page | null = null) =>
  render(<Sidebar zones={flat} activeId="garage" page={page} />);
const entries = () =>
  within(screen.getByRole("navigation"))
    .getAllByRole("link")
    .map((l) => l.textContent);
const title = () => screen.getByRole("button", { name: "Administration" });

describe("Sidebar, Administration section", () => {
  it("is closed on a room page, with the room marked and no entry", () => {
    show();
    expect(title().getAttribute("aria-expanded")).toBe("false");
    expect(entries()).toEqual(["Dashboard", "Home", "Garage", "House", "Modes", "My account"]);
    const marked = screen.getAllByRole("link").filter((a) => a.getAttribute("aria-current"));
    expect(marked.map((a) => a.textContent)).toEqual(["Garage"]);
  });

  it("opens and closes on a click of its title, entries in order", () => {
    show();
    fireEvent.click(title());
    expect(entries().slice(-11, -1)).toEqual([
      "Property",
      "Home Topology",
      "Equipments",
      "Devices",
      "Plugins",
      "Sowel",
      "Users",
      "Version",
      "Resources",
      "Backup",
    ]);
    expect(title().getAttribute("aria-expanded")).toBe("true");
    fireEvent.click(title());
    expect(entries()).toEqual(["Dashboard", "Home", "Garage", "House", "Modes", "My account"]);
  });

  it("shows Home with the tree, Modes, then Administration under its three captions, then My account and Log out; no Energy", () => {
    show();
    fireEvent.click(title());
    const nav = screen.getByRole("navigation");
    const text = nav.textContent!;
    const order = [
      "Home",
      "Garage",
      "Modes",
      "Administration",
      "Property",
      "Connections",
      "System",
      "My account",
      "Log out",
    ].map((word, i, all) => text.indexOf(word, i === 0 ? 0 : text.indexOf(all[i - 1])));
    expect(order.every((i) => i >= 0)).toBe(true);
    expect(order).toEqual([...order].sort((a, b) => a - b));
    expect(text).not.toContain("Energy");
    const captions = Array.from(nav.querySelectorAll("div.text-micro")).map((d) => d.textContent);
    expect(captions).toEqual(["Property", "Connections", "System"]);
  });

  it("the Home entry opens the root zone", () => {
    show();
    fireEvent.click(within(screen.getByRole("navigation")).getByRole("link", { name: "Home" }));
    expect(window.location.hash).toBe("#/zone/root");
  });

  it("marks Modes on #/modes, the Administration block staying closed", () => {
    show("modes");
    expect(title().getAttribute("aria-expanded")).toBe("false");
    const marked = screen.getAllByRole("link").filter((a) => a.getAttribute("aria-current"));
    expect(marked.map((a) => a.textContent)).toEqual(["Modes"]);
    expect(marked[0].getAttribute("href")).toBe("#/modes");
  });

  it("sits in a bottom block under the scrolling room tree, as Sowel's (spec 047)", () => {
    show();
    const nav = screen.getByRole("navigation");
    const [tree, bottom, ...rest] = Array.from(nav.children);
    expect(rest).toEqual([]);
    expect(tree.className).toContain("overflow-y-auto");
    expect(tree.className).toContain("flex-1");
    expect(tree.className).toContain("min-h-0");
    expect(tree.textContent).toContain("Garage");
    for (const c of [
      "border-t",
      "border-border-light",
      "py-2",
      "px-2",
      "min-h-0",
      "overflow-y-auto",
    ])
      expect(bottom.className.split(" ")).toContain(c);
    const section = title().parentElement!;
    expect(section.parentElement).toBe(bottom);
    expect(section.className).not.toContain("border-t");
    // Sowel's Settings entry (My account) follows, then Log out, and nothing after it.
    const account = section.nextElementSibling!;
    expect(account.textContent).toBe("My account");
    expect(account.getAttribute("href")).toBe("#/settings");
    expect(account.nextElementSibling?.textContent).toBe("Log out");
    expect(account.nextElementSibling?.nextElementSibling).toBeNull();
  });

  it("has the same bottom block in the phone's drawer", () => {
    render(<MobileDrawer zones={flat} activeId="garage" page={null} onClose={() => {}} />);
    const [tree, bottom] = Array.from(screen.getByRole("navigation").children);
    expect(tree.className).toContain("overflow-y-auto");
    expect(bottom.className).toContain("border-t");
    expect(bottom.textContent).toContain("Administration");
    expect(bottom.textContent).toContain("Log out");
  });

  it("keeps every room in the scrolling area, many or none", () => {
    const many = flattenZones([
      zone(
        "root",
        "Home",
        Array.from({ length: 20 }, (_, i) => zone(`z${i}`, `Room ${i}`, [], "root")),
      ),
    ]);
    render(<Sidebar zones={many} activeId="z0" page={null} />);
    const [tree, bottom] = Array.from(screen.getByRole("navigation").children);
    expect(tree.textContent).toContain("Room 19");
    expect(bottom.textContent).not.toContain("Room");
    cleanup();
    render(<Sidebar zones={[]} activeId={null} page={null} />);
    const nav = screen.getByRole("navigation");
    expect(nav.lastElementChild?.textContent).toContain("Administration");
    expect(nav.lastElementChild?.textContent).toContain("Log out");
  });

  it.each([
    ["house", "Property"],
    ["devices", "Devices"],
    ["equipments", "Equipments"],
    ["zones", "Home Topology"],
    ["plugins", "Plugins"],
    ["sowel", "Sowel"],
    ["version", "Version"],
    ["resources", "Resources"],
    ["backup", "Backup"],
  ] as const)(
    "is open at %s with its entry marked, no room, and one mark in all",
    (page, label) => {
      show(page);
      expect(title().getAttribute("aria-expanded")).toBe("true");
      const marked = screen.getAllByRole("link").filter((a) => a.getAttribute("aria-current"));
      expect(marked.map((a) => a.textContent)).toEqual([label]);
    },
  );

  it("links each entry in the hash", () => {
    show("devices");
    const hrefs = Object.fromEntries(
      screen.getAllByRole("link").map((a) => [a.textContent, a.getAttribute("href")]),
    );
    expect(hrefs.Devices).toBe("#/devices");
    expect(hrefs.Equipments).toBe("#/equipments");
    expect(hrefs["Home Topology"]).toBe("#/zones");
    expect(hrefs.Property).toBe("#/house");
    expect(hrefs.Sowel).toBe("#/sowel");
    expect(hrefs.Version).toBe("#/version");
    expect(hrefs.Resources).toBe("#/resources");
    expect(hrefs.Backup).toBe("#/backup");
  });

  it("has no Discovery entry in the sidebar nor in the drawer (spec 119)", () => {
    show("devices");
    expect(screen.queryByRole("link", { name: "Discovery" })).toBeNull();
    cleanup();
    render(<MobileDrawer zones={flat} activeId="garage" page="devices" onClose={() => {}} />);
    expect(screen.getByRole("link", { name: "Plugins" })).toBeTruthy();
    expect(screen.queryByRole("link", { name: "Discovery" })).toBeNull();
  });

  it("closes the drawer when an entry is picked, after setting the hash", () => {
    const onClose = vi.fn();
    render(<MobileDrawer zones={flat} activeId="garage" page={null} onClose={onClose} />);
    fireEvent.click(
      within(screen.getByRole("dialog")).getByRole("button", { name: "Administration" }),
    );
    fireEvent.click(within(screen.getByRole("dialog")).getByText("Devices"));
    expect(window.location.hash).toBe("#/devices");
    expect(onClose).toHaveBeenCalledTimes(1);
  });
});

describe("Sidebar, Plugins entry (spec 042, R5.4)", () => {
  const catalogue = (installed: [string, string][], newer: string[]) =>
    installed.map(([id, version]) => ({
      manifest: {
        id,
        name: id,
        version,
        description: "",
        repo: `solite-recipes/${id}`,
        type: "recipe",
      },
      enabled: true,
      installedAt: null,
      status: "connected",
      deviceCount: 0,
      offlineDeviceCount: 0,
      ...(newer.includes(id) ? { latestVersion: "2.0.0" } : {}),
      source: "registry",
    }));

  it("shows the count of installed recipes the catalogue has newer, on the entry", async () => {
    mockApi({
      "GET /api/v1/plugins": {
        body: catalogue(
          [
            ["a", "1.0.0"],
            ["b", "1.0.0"],
            ["c", "1.0.0"],
          ],
          ["a", "c"],
        ),
      },
    });
    show("plugins");
    expect((await screen.findByTestId("plugins-badge")).textContent).toBe("2");
    const entry = screen.getByRole("link", { name: /Plugins/ });
    expect(entry.getAttribute("aria-current")).toBe("page");
    expect(entry.textContent).toBe("Plugins2");
  });

  it("shows no badge when nothing is newer or the read fails", async () => {
    const api = mockApi({
      "GET /api/v1/plugins": { body: catalogue([["a", "1.0.0"]], []) },
    });
    show("plugins");
    await waitFor(() => expect(api.count("GET /api/v1/plugins")).toBe(1));
    expect(screen.queryByTestId("plugins-badge")).toBeNull();
    cleanup();
    const failing = mockApi({ "GET /api/v1/plugins": { status: 500 } });
    show("plugins");
    await waitFor(() => expect(failing.count("GET /api/v1/plugins")).toBe(1));
    expect(screen.getByRole("link", { name: "Plugins" })).toBeTruthy();
    expect(screen.queryByTestId("plugins-badge")).toBeNull();
  });
});

describe("Sidebar, a standard user (spec 077)", () => {
  it("hides the whole Administration block on a desktop, as Sowel's sidebar: My account and Log out stay", () => {
    asStandardUser();
    show();
    expect(screen.queryByRole("button", { name: "Administration" })).toBeNull();
    expect(entries()).toEqual(["Dashboard", "Home", "Garage", "House", "Modes", "My account"]);
    const nav = screen.getByRole("navigation");
    expect(nav.querySelectorAll("div.text-micro")).toHaveLength(0);
    expect(screen.getByRole("button", { name: "Log out" })).toBeTruthy();
  });

  it("lists Topology and Equipments as plain links in the phone's drawer, with no Administration title or caption", () => {
    asStandardUser();
    render(<MobileDrawer zones={flat} activeId="garage" page={null} onClose={() => {}} />);
    expect(screen.queryByRole("button", { name: "Administration" })).toBeNull();
    expect(entries().slice(-3)).toEqual(["My account", "Home Topology", "Equipments"]);
    const nav = screen.getByRole("navigation");
    expect(nav.querySelectorAll("div.text-micro")).toHaveLength(0);
    expect(screen.getByRole("link", { name: "Equipments" }).getAttribute("href")).toBe(
      "#/equipments",
    );
  });

  it("has no dot and sends no read of the version or the plugins, whatever an update", async () => {
    asStandardUser();
    const api = mockApi({
      "GET /api/v1/system/version": {
        body: { current: "0.10.0", latest: "0.11.0", updateAvailable: true, releaseUrl: null },
      },
      "GET /api/v1/plugins": { body: [] },
    });
    show("zones");
    await new Promise((resolve) => setTimeout(resolve, 30));
    expect(api.count("GET /api/v1/system/version")).toBe(0);
    expect(api.count("GET /api/v1/plugins")).toBe(0);
    expect(screen.queryByTestId("admin-update-dot")).toBeNull();
    expect(screen.queryByTestId("version-update-dot")).toBeNull();
  });

  it("marks My account on #/settings, the Administration block staying closed", () => {
    show("settings");
    expect(title().getAttribute("aria-expanded")).toBe("false");
    const marked = screen.getAllByRole("link").filter((a) => a.getAttribute("aria-current"));
    expect(marked.map((a) => a.textContent)).toEqual(["My account"]);
  });
});

describe("Sidebar, Log out", () => {
  it("sends the logout, clears the tokens and ends the session", async () => {
    storeSession("access-0", "refresh-0");
    useAuth.setState({ isAuthenticated: true });
    const api = mockApi({ "POST /api/v1/auth/logout": { status: 204 } });
    show();
    fireEvent.click(screen.getByRole("button", { name: "Log out" }));
    await waitFor(() => expect(useAuth.getState().isAuthenticated).toBe(false));
    expect(api.calls.find((c) => c.key === "POST /api/v1/auth/logout")).toEqual({
      key: "POST /api/v1/auth/logout",
      body: { refreshToken: "refresh-0" },
    });
    expect(localStorage.getItem("sowel_access_token")).toBeNull();
    expect(localStorage.getItem("sowel_refresh_token")).toBeNull();
  });
});

describe("Sidebar, the update dot (spec 073, R3)", () => {
  const VERSION = "GET /api/v1/system/version";
  const PLUGINS = "GET /api/v1/plugins";
  const adminDot = () => screen.queryByTestId("admin-update-dot");
  const versionDot = () => screen.queryByTestId("version-update-dot");
  const update = { current: "0.10.0", latest: "0.11.0", updateAvailable: true, releaseUrl: null };
  const none = { current: "0.10.0", latest: null, updateAvailable: false, releaseUrl: null };
  const newerRecipe = {
    manifest: {
      id: "a",
      name: "a",
      version: "1.0.0",
      description: "",
      repo: "x/a",
      type: "recipe",
    },
    enabled: true,
    installedAt: null,
    status: "connected",
    deviceCount: 0,
    offlineDeviceCount: 0,
    latestVersion: "2.0.0",
    source: "registry",
  };

  it("shows the dot on Version and on the Administration header while an installable update is available", async () => {
    mockApi({ [VERSION]: { body: update } });
    show("version");
    await waitFor(() => expect(versionDot()).toBeTruthy());
    expect(
      within(screen.getByRole("link", { name: "Version" })).getByTestId("version-update-dot"),
    ).toBeTruthy();
    expect(within(title()).getByTestId("admin-update-dot")).toBeTruthy();
  });

  it("shows the dot on the header when the block is closed on a room page", async () => {
    mockApi({ [VERSION]: { body: update } });
    show();
    await waitFor(() => expect(adminDot()).toBeTruthy());
    expect(title().getAttribute("aria-expanded")).toBe("false");
  });

  it("a recipe update only: the dot on the header and Plugins' badge, none on Version", async () => {
    mockApi({ [VERSION]: { body: none }, [PLUGINS]: { body: [newerRecipe] } });
    show("version");
    await waitFor(() => expect(adminDot()).toBeTruthy());
    expect(screen.getByTestId("plugins-badge").textContent).toBe("1");
    expect(versionDot()).toBeNull();
  });

  it("host with no update: no dot anywhere", async () => {
    const api = mockApi({ [VERSION]: { body: none }, [PLUGINS]: { body: [] } });
    show("version");
    await waitFor(() => expect(api.count(VERSION)).toBe(1));
    await new Promise((resolve) => setTimeout(resolve, 20));
    expect(adminDot()).toBeNull();
    expect(versionDot()).toBeNull();
  });

  it("shows no dot with a release that cannot be installed, or an unreadable version", async () => {
    mockApi({
      [VERSION]: {
        body: { current: "0.10.0", latest: "0.12.0", updateAvailable: false, releaseUrl: null },
      },
    });
    show("version");
    await new Promise((resolve) => setTimeout(resolve, 30));
    expect(adminDot()).toBeNull();
    cleanup();
    resetStores();
    mockApi({ [VERSION]: { status: 500, body: { error: "Busy" } } });
    show("version");
    await new Promise((resolve) => setTimeout(resolve, 30));
    expect(adminDot()).toBeNull();
    expect(versionDot()).toBeNull();
  });
});

describe("Sidebar, Sowel's look of the section headers", () => {
  it("puts a separator between the rooms and Modes, and gives Modes the header look", () => {
    show();
    const modes = screen.getByRole("link", { name: "Modes" });
    expect(modes.className).toContain("gap-2");
    expect(modes.querySelector(".text-body")).not.toBeNull();
    const separator = modes.previousElementSibling!;
    expect(separator.className).toContain("border-t");
    expect(separator.className).toContain("my-2");
  });

  it("marks the Administration header as the leaf when folded on an administration page, as the parent when open", () => {
    show("house");
    expect(title().getAttribute("aria-expanded")).toBe("true");
    expect(title().className).not.toContain("bg-primary-light");
    expect(title().querySelector(".text-primary")).not.toBeNull();
    fireEvent.click(title());
    expect(title().className).toContain("bg-primary-light");
  });

  it("opens the drawer as a 280 px panel with a 30 % backdrop and a slide", () => {
    render(<MobileDrawer zones={flat} activeId="garage" page={null} onClose={() => {}} />);
    const panel = screen.getByRole("dialog");
    expect(panel.className).toContain("w-[280px]");
    expect(panel.className).toContain("shadow-lg");
    expect(panel.className).toContain("animate-slide-left");
    expect(panel.previousElementSibling!.className).toContain("bg-black/30");
  });
});
