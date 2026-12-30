import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/preact";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { App } from "../../App";
import {
  FakeWebSocket,
  openSocket,
  storeSession,
  advance,
  dataBinding,
  device,
  homeRoutes,
  authTokens,
  installFakeWebSocket,
  light,
  mockApi,
  resetStores,
  zone,
  type Route,
} from "../../test-utils";
import { changeLanguage, setLanguage } from "../../i18n";
import { useAuth } from "../../store/useAuth";
import { useDevices } from "../../store/useDevices";
import { usePairing } from "../../store/usePairing";
import { DevicesPage } from "./DevicesPage";
import type { Device, EquipmentWithDetails } from "../../types";

const tree = () => [
  zone("root", "Home", [zone("garage", "Garage", [zone("bench", "Bench", [], "garage")], "root")]),
];

beforeEach(() => {
  installFakeWebSocket();
  window.location.hash = "#/devices";
  vi.spyOn(window, "confirm").mockReturnValue(true);
});

afterEach(async () => {
  cleanup();
  resetStores();
  vi.useRealTimers();
  setLanguage("en");
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
  // Preact's effects wait for a frame (a 100 ms timer): let it fire before the test environment goes.
  await new Promise((resolve) => setTimeout(resolve, 120));
});

async function boot(
  devices: Device[] = [],
  extra: Record<string, Route | Route[]> = {},
  equipments: EquipmentWithDetails[] = [],
) {
  const api = mockApi({ ...homeRoutes({ zones: tree(), devices, equipments }), ...extra });
  storeSession();
  render(<App />);
  await openSocket();
  const h1 = await screen.findByRole("heading", { level: 1, name: "Devices" });
  expect(h1.className).toContain("sr-only"); // PageHeader: the top bar names the page below lg
  await waitFor(() => expect(api.count("GET /api/v1/devices")).toBe(1));
  return api;
}

const row = (name: string) => screen.getByText(name).closest("tr")!;

/** A light in the garage that binds the device `relay`. */
function lamp(): EquipmentWithDetails {
  const eq = light("l", "Lumière", "garage", false);
  eq.dataBindings = [
    dataBinding("state", "on_off_state", false, { equipmentId: "l", deviceId: "relay" }),
  ];
  return eq;
}

describe("devices page", () => {
  it("lists the devices sorted by name, with the room and equipment of the one that is bound", async () => {
    await boot([device("relay", "Relay"), device("b", "Alpha"), device("c", "Zeta")], {}, [lamp()]);
    const names = screen
      .getAllByRole("row")
      .slice(1)
      .map((r) => within(r).getAllByRole("cell")[1].textContent);
    expect(names).toEqual(["Alpha", "Relay", "Zeta"]);
    const cell = within(row("Relay")).getAllByRole("cell")[4];
    expect(cell.textContent).toBe("Garage›Lumière");
    expect(within(cell).getByRole("link", { name: "Garage" }).getAttribute("href")).toBe(
      "#/zone/garage",
    );
    expect(within(row("Alpha")).getAllByRole("cell")[4].textContent).toBe("None");
    // Spec 069, R5: no middle dot and no em dash in what the page shows.
    expect(document.body.textContent).not.toMatch(/[\u00b7\u2014]/);
    expect(screen.queryByRole("button", { name: "Create equipment" })).toBeNull();
    expect(screen.queryAllByRole("combobox")).toHaveLength(0);
  });

  it("shows maker, model and the status of each device, and the subtitle", async () => {
    await boot([device("a", "Old one"), device("b", "Newer one", { status: "offline" })]);
    expect(within(row("Newer one")).getByRole("img", { name: "Offline" })).toBeTruthy();
    expect(row("Newer one").textContent).toContain("SONOFF");
    expect(row("Newer one").textContent).toContain("ZBMINIR2");
    expect(screen.getByText("2 devices, 1 online")).toBeTruthy();
    // Spec 069, R5: no middle dot and no em dash in what the page shows.
    expect(document.body.textContent).not.toMatch(/[\u00b7\u2014]/);
  });

  it("changes the column when the equipment is made", async () => {
    await boot([device("relay", "Relay")], {
      "GET /api/v1/equipments": [{ body: [] }, { body: [lamp()] }],
    });
    expect(within(row("Relay")).getAllByRole("cell")[4].textContent).toBe("None");
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
    act(() => FakeWebSocket.last.receive({ type: "equipment.created" }));
    await advance(0);
    expect(within(row("Relay")).getAllByRole("cell")[4].textContent).toBe("Garage›Lumière");
  });

  it("shows when each device was last seen, and never for one never heard (spec 114, R4)", async () => {
    const twoMinutesAgo = new Date(Date.now() - 120_000).toISOString();
    await boot([
      device("a", "Heard", { lastSeen: twoMinutesAgo }),
      device("b", "Silent one", { lastSeen: null }),
    ]);
    expect(within(screen.getAllByRole("row")[0]).getByText("Last seen")).toBeTruthy();
    expect(within(row("Heard")).getAllByRole("cell")[5].textContent).toMatch(/^2.*ago$/);
    expect(within(row("Silent one")).getAllByRole("cell")[5].textContent).toBe("never");
    // Sowel's list: the column hides under the sm width.
    expect(within(row("Heard")).getAllByRole("cell")[5].className).toContain(
      "hidden sm:table-cell",
    );
  });

  it("updates the last seen cell with a live change (spec 114, R4)", async () => {
    await boot([device("a", "Quiet", { lastSeen: null, status: "unknown" })]);
    expect(within(row("Quiet")).getAllByRole("cell")[5].textContent).toBe("never");
    act(() =>
      FakeWebSocket.last.receive({
        type: "device.status_changed",
        deviceId: "a",
        deviceName: "Quiet",
        status: "online",
      }),
    );
    await waitFor(() =>
      expect(within(row("Quiet")).getAllByRole("cell")[5].textContent).toBe("just now"),
    );
  });

  it("speaks French in the last seen column (spec 114, R4)", async () => {
    await boot([device("a", "Muet", { lastSeen: null })], {});
    act(() => setLanguage("fr"));
    expect(await screen.findByText("Vu le")).toBeTruthy();
    expect(within(row("Muet")).getAllByRole("cell")[5].textContent).toBe("jamais");
  });

  it("says there is no device and to allow pairing, with the button there (spec 115, R1)", async () => {
    await boot();
    expect(screen.getByText("No device yet")).toBeTruthy();
    expect(document.querySelector(".w-16.h-16.rounded-full")).toBeTruthy();
    expect(screen.getByText("Allow pairing, then put the device in pairing mode")).toBeTruthy();
    expect(within(screen.getByRole("main")).queryByRole("link")).toBeNull();
    expect(screen.getByRole("button", { name: "Allow pairing" })).toBeTruthy();
  });

  it("shows the error state when the devices cannot be read, and Retry reads again", async () => {
    const api = await boot([], {
      "GET /api/v1/devices": [
        { status: 400, body: { error: "disk error" } },
        { body: [device("a", "Relay")] },
      ],
    });
    expect(await screen.findByText("Connection error")).toBeTruthy();
    expect(screen.getByText("disk error")).toBeTruthy();
    // Sowel's markup: a red circle with the icon, a primary Retry button.
    expect(document.querySelector(".w-16.h-16.rounded-full.bg-error\\/10")).toBeTruthy();
    expect(screen.getByRole("button", { name: "Retry" }).className).toContain("bg-primary-fill");
    fireEvent.click(screen.getByRole("button", { name: "Retry" }));
    await screen.findByText("Relay");
    expect(api.count("GET /api/v1/devices")).toBe(2);
  });

  it("opens the device's page when a row is clicked (spec 030, R2)", async () => {
    await boot([device("relay", "Relay")], {}, [lamp()]);
    fireEvent.click(within(row("Relay")).getAllByRole("cell")[2]);
    expect(window.location.hash).toBe("#/devices/relay");
  });

  it("opens the device's page with Enter or Space on a focused row, not from an inner button", async () => {
    await boot([device("relay", "Relay")], {}, [lamp()]);
    const tr = row("Relay");
    expect(tr.getAttribute("tabindex")).toBe("0");
    fireEvent.keyDown(tr, { key: "Enter" });
    expect(window.location.hash).toBe("#/devices/relay");
    window.location.hash = "#/devices";
    fireEvent.keyDown(tr, { key: " " });
    expect(window.location.hash).toBe("#/devices/relay");
    window.location.hash = "#/devices";
    fireEvent.keyDown(within(tr).getAllByRole("button")[0], { key: "Enter" });
    expect(window.location.hash).toBe("#/devices");
  });

  it("does not open the page on the name editor or Delete", async () => {
    await boot([device("a", "Relay")], { "DELETE /api/v1/devices/a": { status: 204 } });
    fireEvent.click(screen.getByText("Relay"));
    expect(window.location.hash).toBe("#/devices");
    fireEvent.click(screen.getByTitle("Edit name"));
    fireEvent.click(screen.getByRole("textbox"));
    expect(window.location.hash).toBe("#/devices");
    fireEvent.keyDown(screen.getByRole("textbox"), { key: "Escape" });
    (window.confirm as ReturnType<typeof vi.fn>).mockReturnValueOnce(false);
    fireEvent.click(screen.getByRole("button", { name: "Delete" }));
    expect(window.location.hash).toBe("#/devices");
  });

  it("keeps the equipment link and the room link's own address, not the device's", async () => {
    await boot([device("relay", "Relay")], {}, [lamp()]);
    const cell = within(row("Relay")).getAllByRole("cell")[4];
    fireEvent.click(within(cell).getByRole("link", { name: "Lumière" }));
    expect(window.location.hash).toBe("#/equipments/l");
    window.location.hash = "#/devices";
    const room = within(cell).getByRole("link", { name: "Garage" });
    fireEvent.click(room);
    expect(room.getAttribute("href")).toBe("#/zone/garage");
    expect(window.location.hash).not.toBe("#/devices/relay");
  });

  it("shows integration tabs only when the devices come from more than one integration", async () => {
    await boot([device("a", "Relay"), device("b", "Other", { integrationId: "other" })]);
    expect(screen.getByRole("button", { name: /^All(?!ow)/ })).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: /^Zigbee/ }));
    expect(screen.queryByText("Other")).toBeNull();
    expect(screen.getByText("Relay")).toBeTruthy();
  });

  it("shows no tabs for one integration", async () => {
    await boot([device("a", "Relay")]);
    expect(screen.queryByRole("button", { name: /^All(?!ow)/ })).toBeNull();
  });

  it("renames; a refusal shows its text", async () => {
    const api = await boot([device("a", "Relay")], {
      "PUT /api/v1/devices/a": [
        { body: {} },
        { status: 400, body: { error: "Invalid field: name" } },
      ],
    });
    fireEvent.click(screen.getByTitle("Edit name"));
    const input = screen.getByRole("textbox");
    fireEvent.input(input, { target: { value: "Garage light" } });
    fireEvent.keyDown(input, { key: "Enter" });
    await screen.findByText("Garage light");
    expect(api.calls.find((c) => c.key === "PUT /api/v1/devices/a")!.body).toEqual({
      name: "Garage light",
    });
    fireEvent.click(screen.getByTitle("Edit name"));
    fireEvent.input(screen.getByRole("textbox"), { target: { value: "x".repeat(65) } });
    fireEvent.keyDown(screen.getByRole("textbox"), { key: "Enter" });
    expect(await screen.findByText("Invalid field: name")).toBeTruthy();
  });

  it("deletes after confirmation, and sends nothing when cancelled", async () => {
    const api = await boot([device("a", "Relay")], {
      "DELETE /api/v1/devices/a": { status: 204 },
    });
    (window.confirm as ReturnType<typeof vi.fn>).mockReturnValueOnce(false);
    fireEvent.click(screen.getByRole("button", { name: "Delete" }));
    expect(api.count("DELETE /api/v1/devices/a")).toBe(0);
    expect(screen.getByText("Relay")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Delete" }));
    await waitFor(() => expect(screen.queryByText("Relay")).toBeNull());
    expect(api.count("DELETE /api/v1/devices/a")).toBe(1);
  });

  it("keeps the row and shows the text for 5 s when the device is being paired (409)", async () => {
    await boot([device("a", "Relay")], {
      "DELETE /api/v1/devices/a": { status: 409, body: { error: "Device is being paired" } },
    });
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Delete" }));
    });
    await advance(0);
    expect(screen.getByText("Device is being paired")).toBeTruthy();
    expect(screen.getByText("Relay")).toBeTruthy();
    await advance(5000);
    expect(screen.queryByText("Device is being paired")).toBeNull();
  });

  it("removes the row when the device is already gone (404)", async () => {
    await boot([device("a", "Relay")], {
      "DELETE /api/v1/devices/a": { status: 404, body: { error: "Device not found" } },
    });
    fireEvent.click(screen.getByRole("button", { name: "Delete" }));
    await waitFor(() => expect(screen.queryByText("Relay")).toBeNull());
  });

  it("never sends a zoneId for a device", async () => {
    const api = await boot([device("a", "Relay")], {
      "PUT /api/v1/devices/a": { body: {} },
      "DELETE /api/v1/devices/a": { status: 204 },
    });
    fireEvent.click(screen.getByTitle("Edit name"));
    fireEvent.input(screen.getByRole("textbox"), { target: { value: "Other" } });
    fireEvent.keyDown(screen.getByRole("textbox"), { key: "Enter" });
    await screen.findByText("Other");
    fireEvent.click(screen.getByRole("button", { name: "Delete" }));
    await waitFor(() => expect(screen.queryByText("Other")).toBeNull());
    for (const call of api.calls) {
      expect(JSON.stringify(call.body ?? {})).not.toContain("zoneId");
    }
  });
});

const PERMIT = "/api/v1/integrations/solite/permit-join";
const fake = () =>
  vi.useFakeTimers({ toFake: ["setInterval", "clearInterval", "setTimeout", "clearTimeout"] });
/** The radio as the route shows it: `POST` sets the window, `GET` reads it. */
function radio() {
  const radio = {
    state: { permitJoin: false, remaining: 0 },
    routes: {} as Record<string, Route>,
  };
  radio.routes = {
    [`GET ${PERMIT}`]: () => ({ body: radio.state }),
    [`POST ${PERMIT}`]: ({ body }) => {
      const time = (body as { time: number }).time;
      radio.state =
        time > 0 ? { permitJoin: true, remaining: time } : { permitJoin: false, remaining: 0 };
      return { status: 202, body: radio.state };
    },
  };
  return radio;
}
const discover = (d: Device) =>
  act(() => FakeWebSocket.last.receive({ type: "device.discovered", device: d }));
const names = () =>
  screen
    .getAllByRole("row")
    .slice(1)
    .map((r) => within(r).getAllByRole("cell")[1].textContent);
const allow = async () =>
  act(async () => {
    fireEvent.click(screen.getByRole("button", { name: "Allow pairing" }));
  });

describe("pairing on the devices page (spec 115)", () => {
  it("Allow pairing posts 180, shows the strip with its countdown and hides the button", async () => {
    fake();
    const r = radio();
    const api = await boot([device("a", "Known")], r.routes);
    expect(screen.queryByRole("status")).toBeNull();
    await allow();
    expect(api.calls.find((c) => c.key === `POST ${PERMIT}`)!.body).toEqual({ time: 180 });
    await advance(0);
    const strip = screen.getByRole("status");
    expect(strip.textContent).toContain("Pairing allowed: put the device in pairing mode");
    expect(strip.className).toContain("bg-primary-light");
    expect(strip.className).toContain("border-primary");
    expect(strip.className).toContain("rounded-md");
    expect(within(strip).getByText("180 s").className).toContain("tabular-nums");
    expect(strip.textContent).not.toContain("found");
    expect(screen.queryByRole("button", { name: "Allow pairing" })).toBeNull();
    r.state = { permitJoin: true, remaining: 179 };
    await advance(1000);
    expect(screen.getByText("179 s")).toBeTruthy();
  });

  it("the pulsing dot pulses only without reduced motion", async () => {
    fake();
    await boot([device("a", "Known")], {
      [`GET ${PERMIT}`]: { body: { permitJoin: true, remaining: 100 } },
    });
    await advance(0);
    const dot = screen.getByRole("status").querySelector("span[aria-hidden]")!;
    expect(dot.className).toContain("motion-safe:animate-pulse");
    expect(dot.className).not.toMatch(/(^|\s)animate-pulse/);
  });

  it("Stop posts 0, the strip goes and the button comes back", async () => {
    fake();
    const api = await boot([device("a", "Known")], radio().routes);
    await allow();
    await advance(0);
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Stop" }));
    });
    expect(api.calls.filter((c) => c.key === `POST ${PERMIT}`).map((c) => c.body)).toEqual([
      { time: 180 },
      { time: 0 },
    ]);
    await advance(0);
    expect(screen.queryByRole("status")).toBeNull();
    expect(screen.getByRole("button", { name: "Allow pairing" })).toBeTruthy();
  });

  it("the strip goes and the button comes back when the countdown ends", async () => {
    fake();
    const r = radio();
    await boot([device("a", "Known")], r.routes);
    await allow();
    await advance(0);
    expect(screen.getByRole("status")).toBeTruthy();
    r.state = { permitJoin: true, remaining: 1 };
    await advance(1000);
    expect(screen.getByRole("status")).toBeTruthy();
    r.state = { permitJoin: false, remaining: 0 };
    await advance(1000);
    expect(screen.queryByRole("status")).toBeNull();
    expect(screen.getByRole("button", { name: "Allow pairing" })).toBeTruthy();
  });

  it("opened while pairing is already open (another tab): the strip with the remaining time", async () => {
    await boot([device("a", "Known")], {
      [`GET ${PERMIT}`]: { body: { permitJoin: true, remaining: 100 } },
    });
    expect(await screen.findByText("100 s")).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Allow pairing" })).toBeNull();
  });

  it("shows the radio's refusal under the strip", async () => {
    fake();
    const r = radio();
    await boot([device("a", "Known")], r.routes);
    await allow();
    r.state = { permitJoin: false, remaining: 0, error: "the radio refused" } as typeof r.state;
    await advance(1000);
    expect(screen.getByText("the radio refused")).toBeTruthy();
  });

  it("shows the text of a failed read in the error line, no strip, the button stays", async () => {
    await boot([device("a", "Known")], {
      [`GET ${PERMIT}`]: { status: 400, body: { error: "radio unreachable" } },
    });
    expect(await screen.findByText("radio unreachable")).toBeTruthy();
    expect(screen.queryByRole("status")).toBeNull();
    expect(screen.getByRole("button", { name: "Allow pairing" })).toBeTruthy();
  });

  it("shows the text of a refused Stop under the strip", async () => {
    fake();
    const r = radio();
    const post = r.routes[`POST ${PERMIT}`] as (req: { method: string; body: unknown }) => {
      status?: number;
      body?: unknown;
    };
    let posts = 0;
    r.routes[`POST ${PERMIT}`] = (req) =>
      ++posts === 1 ? post(req) : { status: 400, body: { error: "stop refused" } };
    await boot([device("a", "Known")], r.routes);
    await allow();
    await advance(0);
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Stop" }));
    });
    await advance(0);
    expect(screen.getByText("stop refused")).toBeTruthy();
    expect(screen.getByRole("status")).toBeTruthy();
  });

  it("a device discovered is first, New, highlighted; the strip counts it; the paired ones follow by name", async () => {
    await boot([device("a", "Alpha"), device("z", "Zeta")], {
      [`GET ${PERMIT}`]: { body: { permitJoin: true, remaining: 100 } },
    });
    await screen.findByText("100 s");
    await discover(device("b", "Fresh"));
    expect(names()).toEqual(["FreshNew", "Alpha", "Zeta"]);
    expect(row("Fresh").className).toContain("bg-primary-light");
    expect(row("Alpha").className).not.toMatch(/(^|\s)bg-primary-light(\s|$)/);
    expect(screen.getByRole("status").textContent).toContain("1 found");
    await discover(device("c", "Fresher"));
    expect(names()).toEqual(["FresherNew", "FreshNew", "Alpha", "Zeta"]);
    expect(screen.getByRole("status").textContent).toContain("2 found");
  });

  it("marks a device discovered even when pairing was not allowed from the page", async () => {
    await boot([device("a", "Alpha")]);
    await discover(device("b", "Fresh"));
    expect(names()).toEqual(["FreshNew", "Alpha"]);
    expect(screen.queryByRole("status")).toBeNull();
  });

  it("puts the marked device first in its tab and in All, with two integrations", async () => {
    await boot([
      device("a", "Alpha"),
      device("o", "Other one", { integrationId: "other" }),
      device("p", "Another", { integrationId: "other" }),
    ]);
    await discover(device("n", "Zzz fresh", { integrationId: "other" }));
    expect(names()[0]).toBe("Zzz freshNew");
    fireEvent.click(screen.getByRole("button", { name: /^other/ }));
    expect(names()).toEqual(["Zzz freshNew", "Another", "Other one"]);
  });

  it("Set up on a new row opens the Setup dialog, not the device's page; a paired row has none", async () => {
    await boot([device("a", "Alpha")], {
      "GET /api/v1/devices/b/setup-proposal": { body: {} },
    });
    await discover(device("b", "Fresh"));
    expect(within(row("Alpha")).queryByRole("button", { name: /Set up/ })).toBeNull();
    fireEvent.click(within(row("Fresh")).getByRole("button", { name: "Set up Fresh" }));
    expect(await screen.findByText("Set up Fresh")).toBeTruthy();
    expect(window.location.hash).toBe("#/devices");
  });

  it("a marked device removed leaves the list and the count, and its Setup dialog closes", async () => {
    await boot([], { [`GET ${PERMIT}`]: { body: { permitJoin: true, remaining: 100 } } });
    await screen.findByText("100 s");
    await discover(device("b", "Fresh"));
    await discover(device("c", "Fresher"));
    expect(screen.getByRole("status").textContent).toContain("2 found");
    fireEvent.click(within(row("Fresh")).getByRole("button", { name: "Set up Fresh" }));
    await screen.findByRole("dialog");
    act(() => FakeWebSocket.last.receive({ type: "device.removed", deviceId: "b" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(screen.queryByText("Fresh")).toBeNull();
    expect(screen.getByRole("status").textContent).toContain("1 found");
    // Paired again in the same visit: marked again, its dialog not reopened by itself.
    await discover(device("b", "Fresh"));
    expect(screen.getByRole("status").textContent).toContain("2 found");
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("the marks stay after Stop and the count goes on when pairing is allowed again", async () => {
    fake();
    await boot([], radio().routes);
    await allow();
    await advance(0);
    await discover(device("b", "Fresh"));
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Stop" }));
    });
    await advance(0);
    expect(screen.queryByRole("status")).toBeNull();
    expect(names()).toEqual(["FreshNew"]);
    await allow();
    await advance(0);
    expect(screen.getByRole("status").textContent).toContain("1 found");
  });

  it("the marks go when the page is left and opened again", async () => {
    await boot([device("a", "Alpha")]);
    await discover(device("b", "Fresh"));
    expect(screen.getByText("New")).toBeTruthy();
    act(() => {
      window.location.hash = "#/modes";
      window.dispatchEvent(new HashChangeEvent("hashchange"));
    });
    await screen.findByRole("heading", { level: 1, name: "Modes" });
    act(() => {
      window.location.hash = "#/devices";
      window.dispatchEvent(new HashChangeEvent("hashchange"));
    });
    await screen.findByRole("heading", { level: 1, name: "Devices" });
    expect(screen.queryByText("New")).toBeNull();
    expect(screen.getByText("Fresh")).toBeTruthy();
  });

  it("a standard user's page has no button, no strip, no Set up; the empty text is plain", async () => {
    useAuth.setState({ user: authTokens("a", "r", "standard").user });
    mockApi({ ...homeRoutes({ zones: tree(), devices: [] }) });
    render(<DevicesPage />);
    expect(screen.getByText("No device yet")).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Allow pairing" })).toBeNull();
    expect(screen.queryByText(/Allow pairing, then/)).toBeNull();
    expect(screen.queryByRole("link")).toBeNull();
    act(() => useDevices.getState().addDevice(device("b", "Fresh")));
    act(() => usePairing.getState().markNew("b"));
    expect(screen.getByText("Fresh")).toBeTruthy();
    expect(screen.queryByRole("button", { name: /Set up/ })).toBeNull();
    expect(screen.queryByRole("status")).toBeNull();
  });

  it("speaks French", async () => {
    await boot([device("a", "Alpha")], radio().routes);
    act(() => changeLanguage("fr"));
    fireEvent.click(await screen.findByRole("button", { name: "Autoriser l'appairage" }));
    await screen.findByRole("status");
    await discover(device("b", "Frais"));
    await discover(device("c", "Plus frais"));
    const strip = screen.getByRole("status");
    expect(strip.textContent).toContain("Appairage autorisé : mettez l'appareil en mode appairage");
    expect(strip.textContent).toContain("2 trouvés");
    expect(screen.getByRole("button", { name: "Arrêter" })).toBeTruthy();
    expect(screen.getAllByRole("button", { name: /^Configurer/ })).toHaveLength(2);
  });
});
