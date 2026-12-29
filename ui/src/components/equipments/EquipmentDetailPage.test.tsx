import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/preact";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { useDevices } from "../../store/useDevices";
import { useEquipments } from "../../store/useEquipments";
import { useZones } from "../../store/useZones";
import {
  advance,
  asStandardUser,
  dataBinding,
  device,
  equipment,
  fixtures,
  light,
  mockApi,
  resetStores,
  sensor,
  zone,
  type Route,
} from "../../test-utils";
import type { EquipmentWithDetails, OrderBindingWithDetails } from "../../types";
import {
  appliance,
  awning,
  energyMeter,
  gate,
  heater,
  poolCover,
  vmc,
  waterHeater,
  waterValve,
} from "../dashboard/tile-fixtures";
import { ChangeDeviceModal, DevicesSection, EquipmentDetailPage } from "./EquipmentDetailPage";

const EQ = "/api/v1/equipments";
const tree = () => [zone("root", "Home", [zone("garage", "Garage", [], "root")])];

/** Whether the sparklines are on screen: Sowel's `Sparkline` fetches once it is. */
let visible = false;

beforeEach(() => {
  visible = false;
  vi.stubGlobal(
    "IntersectionObserver",
    class {
      callback: (entries: { isIntersecting: boolean }[]) => void;
      constructor(callback: (entries: { isIntersecting: boolean }[]) => void) {
        this.callback = callback;
      }
      observe() {
        if (visible) this.callback([{ isIntersecting: true }]);
      }
      disconnect() {}
    },
  );
  window.location.hash = "";
  vi.spyOn(window, "confirm").mockReturnValue(true);
});

afterEach(async () => {
  cleanup();
  resetStores();
  vi.useRealTimers();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
  await new Promise((resolve) => setTimeout(resolve, 50));
});

function setup(
  equipments: EquipmentWithDetails[],
  routes: Record<string, Route | Route[]> = {},
  id = equipments[0]?.id ?? "l",
) {
  const api = mockApi({
    [`GET ${EQ}`]: { body: equipments },
    "GET /api/v1/devices": { body: [fixtures.zbminir2()] },
    "GET /api/v1/devices/zb": { body: fixtures.zbminir2() },
    ...routes,
  });
  useZones.setState({ tree: tree() });
  useEquipments.setState({ equipments, loaded: true });
  render(<EquipmentDetailPage equipmentId={id} />);
  return api;
}

/** A meter with the box's four counters (180 Wh) and the four live measures (spec 096). */
function meterWithCounters(
  id: string,
  type: "energy_meter" | "energy_production_meter",
): EquipmentWithDetails {
  const base = energyMeter(id, "Meter", "garage", 1257, { type });
  const entry = (alias: string) => ({
    alias,
    value: 180,
    unit: "Wh",
    category: "energy" as const,
    lastUpdated: new Date().toISOString(),
  });
  const bound = (alias: string, category: "voltage" | "current" | "generic", value: number) =>
    dataBinding(alias, category, value, {
      equipmentId: id,
      lastUpdated: new Date().toISOString(),
    });
  return {
    ...base,
    dataBindings: [
      ...base.dataBindings,
      bound("voltage", "voltage", 231),
      bound("current", "current", 5.4),
      bound("power_factor", "generic", 0.98),
    ],
    computedData: ["energy_hour", "energy_day", "energy_month", "energy_year"].map(entry),
  };
}

const openRow = (name: RegExp | string) => fireEvent.click(screen.getByRole("button", { name }));

/** A light bound to the ZBMINIR2 (`zb`) through its `state` order only: its `state` data is missing. */
function lightMissingState(extra: Partial<EquipmentWithDetails> = {}): EquipmentWithDetails {
  const base = light("l", "Garage light", "garage", false);
  const order: OrderBindingWithDetails = {
    ...base.orderBindings[0],
    deviceId: "zb",
    deviceName: "ZBMINIR2",
    deviceOrderId: "zb-o-state",
  };
  return { ...base, dataBindings: [], orderBindings: [order], ...extra };
}

/** A light bound to `zb` through both its bindings. */
function boundLight(extra: Partial<EquipmentWithDetails> = {}): EquipmentWithDetails {
  const base = lightMissingState();
  return {
    ...base,
    dataBindings: [
      dataBinding("state", "on_off_state", false, {
        id: "db-state",
        equipmentId: "l",
        deviceId: "zb",
        deviceName: "ZBMINIR2",
        deviceDataId: "zb-state",
      }),
    ],
    ...extra,
  };
}

describe("EquipmentDetailPage (spec 030, R3)", () => {
  it("shows the header, the light's control and the configuration rows", () => {
    setup([boundLight()]);
    expect(screen.getByRole("heading", { level: 1, name: "Garage light" })).toBeTruthy();
    expect(screen.getByText(/Light \(On\/Off\), Garage/)).toBeTruthy();
    // Sowel's full control: a button showing the light's state (off here).
    expect(screen.getByRole("button", { name: "Off" })).toBeTruthy();
    expect(screen.getByRole("heading", { level: 3, name: "Controls" })).toBeTruthy();
    for (const row of [/Activation/, /Devices/, /Bindings/, /Delete equipment/]) {
      expect(screen.getByRole("button", { name: row })).toBeTruthy();
    }
    expect(screen.getByRole("button", { name: "Edit" })).toBeTruthy();
    // Spec 069, R5: no middle dot and no em dash in what the page shows.
    expect(document.body.textContent).not.toMatch(/[\u00b7\u2014]/);
  });

  it("shows Disabled in the header and no control for a disabled equipment", () => {
    setup([boundLight({ enabled: false })]);
    expect(screen.getByText("Disabled", { selector: "span.text-warning-ink" })).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Off" })).toBeNull();
    expect(screen.queryByRole("heading", { level: 3, name: "Controls" })).toBeNull();
  });

  it("an appliance shows its panel with its state and power (spec 091)", () => {
    setup([appliance("a", "Washer", "garage", { power: 800, state: "running" })]);
    expect(screen.getByText("Running")).toBeTruthy();
    expect(screen.getByText(/800\s*W/)).toBeTruthy();
    expect(screen.getByText(/Appliance, Garage/)).toBeTruthy();
  });

  it("an energy meter lists its power and its energy as stored in its bindings (spec 091)", () => {
    setup([energyMeter("m", "Meter", "garage", 1257, { energy: 12000 })]);
    expect(screen.getByText(/Energy Meter \(sub-meter\), Garage/)).toBeTruthy();
    openRow(/Bindings/);
    expect(screen.getByText("energy")).toBeTruthy();
    expect(screen.getByText("power")).toBeTruthy();
  });

  it("an energy meter with computed data shows the Energy card: Consumption, four tiles and the live measures (spec 096)", () => {
    setup([meterWithCounters("m", "energy_meter")]);
    const card = screen.getByRole("heading", { level: 3, name: "Energy" }).parentElement!;
    expect(within(card).getByText("Energy consumption")).toBeTruthy();
    for (const label of ["Current hour", "Today", "This month", "This year"]) {
      expect(within(card).getByText(label)).toBeTruthy();
    }
    expect(within(card).getAllByText("180")).toHaveLength(4);
    expect(within(card).getAllByText("Wh")).toHaveLength(4);
    expect(within(card).getByText("Electrical metering")).toBeTruthy();
    for (const label of ["Power", "Voltage", "Current", "Power factor"]) {
      expect(within(card).getByText(label)).toBeTruthy();
    }
    expect(within(card).getByText("231")).toBeTruthy();
    expect(within(card).getByText("0.98")).toBeTruthy();
  });

  it("an energy production meter says Production, not consumption (spec 096)", () => {
    setup([meterWithCounters("p", "energy_production_meter")]);
    expect(screen.getByText("Energy produced")).toBeTruthy();
    expect(screen.queryByText("Energy consumption")).toBeNull();
  });

  it("a meter without computed data and without bindings has no Energy card (spec 096)", () => {
    setup([{ ...energyMeter("m", "Meter", "garage", null), computedData: undefined }]);
    // The card is in the page but hidden by CSS (`has-[[data-energy-section]]`) when no section is.
    expect(document.querySelector("[data-energy-section]")).toBeNull();
  });

  it("a light has no Energy card (spec 096)", () => {
    setup([light("l", "Garage light", "garage", false)]);
    expect(screen.queryByRole("heading", { level: 3, name: "Energy" })).toBeNull();
  });

  it("a live energy_day event of 1500 Wh shows 1.5 kWh in the tile (spec 096)", () => {
    setup([meterWithCounters("m", "energy_meter")]);
    act(() => {
      useEquipments.getState().handleEquipmentDataChanged("m", "energy_day", 1500);
    });
    expect(screen.getByText("1.5")).toBeTruthy();
    expect(screen.getByText("kWh")).toBeTruthy();
    expect(screen.getAllByText("180")).toHaveLength(3);
  });

  it("a gate shows its state and one button, and lists its virtual binding as served (spec 091)", () => {
    setup([gate("ga", "Gate", "garage", "closed")]);
    expect(screen.getByText(/Gate, Garage/)).toBeTruthy();
    expect(screen.getByRole("heading", { level: 3, name: "Controls" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Open" })).toBeTruthy();
    openRow(/Bindings/);
    expect(screen.getByText("(opening_state)")).toBeTruthy();
    // The virtual binding cannot be removed: one remove button for the one real binding at most.
    expect(screen.getAllByTestId("data-binding")[0].querySelector("button")).toBeNull();
  });

  it("a ventilation shows its speed selector in the Controls card, only while enabled (spec 094)", async () => {
    const api = setup([vmc("vm", "Ventilation", "garage", true, false)], {
      "POST /api/v1/equipments/vm/orders/speed": { body: { success: true } },
    });
    expect(screen.getByRole("heading", { level: 3, name: "Controls" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "V1" }).getAttribute("aria-pressed")).toBe("true");
    fireEvent.click(screen.getByRole("button", { name: "V2" }));
    await waitFor(() =>
      expect(
        api.calls.find((c) => c.key === "POST /api/v1/equipments/vm/orders/speed")?.body,
      ).toEqual({ value: "v2" }),
    );
    cleanup();
    setup([vmc("vm", "Ventilation", "garage", true, false, { enabled: false })]);
    expect(screen.queryByRole("button", { name: "V2" })).toBeNull();
  });

  it("an awning and a pool cover show the shutter's control (spec 091)", () => {
    setup([awning("aw", "Awning", "garage", 100)]);
    expect(screen.getByTitle("Retract")).toBeTruthy();
    cleanup();
    setup([poolCover("pc", "Cover", "garage", 40)]);
    expect(screen.getByTitle("Open")).toBeTruthy();
    openRow(/Bindings/);
    expect(screen.getByText("(opening_state)")).toBeTruthy();
  });

  it("shows a sensor's values, also when disabled", () => {
    setup([sensor("s", "Climate", "garage", { enabled: false })]);
    expect(screen.getByText(/12\.6/)).toBeTruthy();
    expect(screen.getByRole("heading", { level: 3, name: "Values" })).toBeTruthy();
  });

  it("draws the 24 hour sparkline of a recorded measure, from the history route (spec 067)", async () => {
    visible = true;
    const api = setup([sensor("s", "Garage sensor", "garage")], {
      "GET /api/v1/history/s": { body: { aliases: ["temperature", "humidity"] } },
      "GET /api/v1/history/sparkline/s/temperature": { body: { values: [12, 14, 13, 15] } },
      "GET /api/v1/history/sparkline/s/humidity": { body: { values: [] } },
    });
    expect(await screen.findByText("Last 24 hours")).toBeTruthy();
    await waitFor(() => expect(api.count("GET /api/v1/history/sparkline/s/temperature")).toBe(1));
    await waitFor(() => expect(document.querySelectorAll("svg path").length).toBeGreaterThan(1));
    expect(api.count("GET /api/v1/history/sparkline/s/humidity")).toBe(1);
  });

  it("draws the sparklines of the aliases `GET /history/:id` answers, not of a category list (spec 116)", async () => {
    visible = true;
    const plug = sensor("p", "Plug", "garage", {
      dataBindings: [
        dataBinding("temperature", "temperature", 21, { equipmentId: "p", unit: "°C" }),
        dataBinding("power", "voltage", 42, { equipmentId: "p", unit: "W" }),
        dataBinding("setpoint", "voltage", 19, { equipmentId: "p", unit: "°C" }),
        dataBinding("battery", "battery", 80, { equipmentId: "p", unit: "%" }),
      ],
    });
    const api = setup([plug], {
      "GET /api/v1/history/p": { body: { aliases: ["power", "setpoint", "temperature"] } },
      "GET /api/v1/history/sparkline/p/power": { body: { values: [40, 42] } },
      "GET /api/v1/history/sparkline/p/setpoint": { body: { values: [19, 19] } },
      "GET /api/v1/history/sparkline/p/temperature": { body: { values: [21, 21] } },
    });
    await waitFor(() => expect(api.count("GET /api/v1/history/sparkline/p/power")).toBe(1));
    expect(api.count("GET /api/v1/history/sparkline/p/setpoint")).toBe(1);
    expect(api.count("GET /api/v1/history/sparkline/p/battery")).toBe(0);
  });

  it("shows the history panel under the Values card, the first alias open (spec 116)", async () => {
    visible = true;
    const api = setup([sensor("s", "Garage sensor", "garage")], {
      "GET /api/v1/history/s": { body: { aliases: ["temperature", "humidity"] } },
      "GET /api/v1/history/s/temperature?from=-24h&aggregation=auto": {
        body: { points: [{ time: "2026-12-13T10:00:00.000Z", value: 12 }], resolution: "raw" },
      },
      "GET /api/v1/history/sparkline/s/temperature": { body: { values: [] } },
      "GET /api/v1/history/sparkline/s/humidity": { body: { values: [] } },
    });
    await waitFor(() => expect(screen.getByText("Chart")).toBeTruthy());
    await waitFor(() =>
      expect(api.count("GET /api/v1/history/s/temperature?from=-24h&aggregation=auto")).toBe(1),
    );
    const values = screen.getByRole("heading", { level: 3, name: "Values" });
    const panel = screen.getByText("Chart");
    expect(values.compareDocumentPosition(panel) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  });

  it("no history alias: no panel and no sparkline (spec 116)", async () => {
    visible = true;
    const api = setup([sensor("s", "Garage sensor", "garage")], {
      "GET /api/v1/history/s": { body: { aliases: [] } },
    });
    await waitFor(() => expect(api.count("GET /api/v1/history/s")).toBe(1));
    expect(screen.queryByText("Chart")).toBeNull();
    expect(screen.queryByText("Last 24 hours")).toBeNull();
    expect(api.calls.some((c) => c.key.includes("/sparkline/"))).toBe(false);
  });

  it("shows a refused order's text for 5 s under the control", async () => {
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
    setup([boundLight()], {
      [`POST ${EQ}/l/orders/state`]: { status: 502, body: { error: "device did not answer" } },
    });
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Off" }));
    });
    await advance(0);
    expect(screen.getByText("device did not answer")).toBeTruthy();
    await advance(5100);
    expect(screen.queryByText("device did not answer")).toBeNull();
  });

  it("a standard user (spec 077): no Edit, no Configuration card, the controls and the values stay, an order is sent", async () => {
    asStandardUser();
    const api = setup([boundLight()], { [`POST ${EQ}/l/orders/state`]: { body: {} } });
    expect(screen.getByRole("heading", { level: 1, name: "Garage light" })).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Edit" })).toBeNull();
    expect(screen.queryByRole("heading", { level: 3, name: "Configuration" })).toBeNull();
    for (const row of [/Activation/, /Devices/, /Bindings/, /Delete equipment/]) {
      expect(screen.queryByRole("button", { name: row })).toBeNull();
    }
    expect(screen.getByRole("heading", { level: 3, name: "Controls" })).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Off" }));
    await waitFor(() => expect(api.count(`POST ${EQ}/l/orders/state`)).toBe(1));
  });

  it("goes back to the room, or to Equipments when the room is unknown", () => {
    setup([boundLight()]);
    const back = screen.getByText("Garage", { selector: "a" });
    expect(back.getAttribute("href")).toBe("#/zone/garage");
    cleanup();
    setup([boundLight({ zoneId: "nowhere" })]);
    expect(screen.getByRole("link", { name: "Equipments" }).getAttribute("href")).toBe(
      "#/equipments",
    );
  });

  it("goes back to the dashboard when the page was opened from one of its tiles", () => {
    useZones.setState({ tree: tree() });
    useEquipments.setState({ equipments: [boundLight()], loaded: true });
    mockApi({ [`GET ${EQ}`]: { body: [boundLight()] } });
    render(<EquipmentDetailPage equipmentId="l" from="dashboard" />);
    const back = screen.getByRole("link", { name: "Dashboard" });
    expect(back.getAttribute("href")).toBe("#/dashboard");
  });

  it("opens the form in edit mode with the name and the room", () => {
    setup([boundLight()]);
    fireEvent.click(screen.getByRole("button", { name: "Edit" }));
    expect(screen.getByRole("dialog", { name: "Edit equipment" })).toBeTruthy();
    expect((screen.getByLabelText("Name") as HTMLInputElement).value).toBe("Garage light");
    expect((screen.getByLabelText("Zone") as HTMLSelectElement).value).toBe("garage");
    expect((screen.getByLabelText("Type") as HTMLSelectElement).disabled).toBe(true);
  });

  describe("not found", () => {
    it("says Equipment not found with the back link, once the store is loaded", () => {
      setup([boundLight()], {}, "other");
      expect(screen.getByText("Equipment not found")).toBeTruthy();
      expect(screen.getByRole("link", { name: "Equipments" }).getAttribute("href")).toBe(
        "#/equipments",
      );
    });

    it("says nothing before the first read", () => {
      mockApi({});
      useEquipments.setState({ equipments: [], loaded: false });
      const { container } = render(<EquipmentDetailPage equipmentId="l" />);
      expect(container.textContent).toBe("");
      expect(screen.queryByText("Equipment not found")).toBeNull();
    });

    it("says Equipment not found when the equipment leaves the store (equipment.removed)", () => {
      setup([boundLight()]);
      expect(screen.getByRole("heading", { level: 1, name: "Garage light" })).toBeTruthy();
      act(() => useEquipments.setState({ equipments: [] }));
      expect(screen.getByText("Equipment not found")).toBeTruthy();
    });

    it("shows the error and Retry, which reads the equipments again, when they cannot be read", async () => {
      const api = mockApi({ [`GET ${EQ}`]: { body: [boundLight()] } });
      useEquipments.setState({ equipments: [], loaded: false, error: "Cannot reach Solite" });
      render(<EquipmentDetailPage equipmentId="l" />);
      expect(screen.getByText("Cannot reach Solite")).toBeTruthy();
      fireEvent.click(screen.getByRole("button", { name: "Retry" }));
      await waitFor(() => expect(api.count(`GET ${EQ}`)).toBe(1));
      expect(await screen.findByRole("heading", { level: 1, name: "Garage light" })).toBeTruthy();
    });
  });

  describe("bindings", () => {
    it("removes a data binding with a DELETE and no confirmation", async () => {
      const api = setup([boundLight()], {
        [`DELETE ${EQ}/l/data-bindings/db-state`]: { status: 204 },
      });
      openRow(/Bindings/);
      const row = screen.getByTestId("data-binding");
      fireEvent.click(within(row).getByRole("button", { name: "Remove" }));
      await waitFor(() => expect(api.count(`DELETE ${EQ}/l/data-bindings/db-state`)).toBe(1));
      expect(window.confirm).not.toHaveBeenCalled();
      await waitFor(() => expect(api.count(`GET ${EQ}`)).toBe(1));
    });

    it("sends one DELETE for a double click on Remove", async () => {
      const api = setup([boundLight()], {
        [`DELETE ${EQ}/l/data-bindings/db-state`]: { status: 204 },
      });
      openRow(/Bindings/);
      const button = within(screen.getByTestId("data-binding")).getByRole("button", {
        name: "Remove",
      });
      fireEvent.click(button);
      fireEvent.click(button);
      await waitFor(() => expect(api.count(`DELETE ${EQ}/l/data-bindings/db-state`)).toBe(1));
      await new Promise((r) => setTimeout(r, 20));
      expect(api.count(`DELETE ${EQ}/l/data-bindings/db-state`)).toBe(1);
    });

    it("shows the refusal of a data binding removal", async () => {
      setup([boundLight()], {
        [`DELETE ${EQ}/l/data-bindings/db-state`]: { status: 400, body: { error: "Refused" } },
      });
      openRow(/Bindings/);
      fireEvent.click(
        within(screen.getByTestId("data-binding")).getByRole("button", { name: "Remove" }),
      );
      expect(await screen.findByText("Refused")).toBeTruthy();
    });

    it("sends the DELETE of an order binding, shows its refusal, and clears it after 5 s", async () => {
      vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
      const api = setup([boundLight()], {
        [`DELETE ${EQ}/l/order-bindings/ob-l`]: { status: 400, body: { error: "Order refused" } },
      });
      openRow(/Bindings/);
      await act(async () => {
        fireEvent.click(
          within(screen.getByTestId("order-binding")).getByRole("button", { name: "Remove" }),
        );
      });
      await advance(0);
      expect(api.count(`DELETE ${EQ}/l/order-bindings/ob-l`)).toBe(1);
      expect(screen.getByText("Order refused")).toBeTruthy();
      await advance(5100);
      expect(screen.queryByText("Order refused")).toBeNull();
    });

    it("lists the bindings with their alias, category, device, key and value", () => {
      setup([boundLight()]);
      openRow(/Bindings/);
      const data = screen.getByTestId("data-binding");
      expect(data.textContent).toContain("state");
      expect(data.textContent).toContain("(on_off_state)");
      expect(data.textContent).toContain("ZBMINIR2");
      expect(screen.getByTestId("order-binding").textContent).toContain("(enum)");
      cleanup();
      setup([equipment("e", "Empty", "sensor", "garage")]);
      openRow(/Bindings/);
      expect(screen.getAllByText("None")).toHaveLength(2);
    });

    it("shows the banner with the count once opened, not before", async () => {
      const api = setup([lightMissingState()]);
      expect(screen.queryByText(/new data point/)).toBeNull();
      expect(api.count("GET /api/v1/devices/zb")).toBe(0);
      openRow(/Bindings/);
      expect(await screen.findByText("1 new binding available from its devices.")).toBeTruthy();
      expect(api.count("GET /api/v1/devices/zb")).toBe(1);
    });

    it("puts the missing binding back from the banner", async () => {
      const api = setup([lightMissingState()], {
        [`POST ${EQ}/l/data-bindings`]: { status: 201, body: {} },
      });
      openRow(/Bindings/);
      await screen.findByText("1 new binding available from its devices.");
      fireEvent.click(screen.getByRole("button", { name: "Review" }));
      fireEvent.click(await screen.findByRole("button", { name: "Add 1" }));
      await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
      const post = api.calls.find((c) => c.key === `POST ${EQ}/l/data-bindings`)!;
      expect(post.body).toEqual({ deviceDataId: "zb-state", alias: "state" });
    });

    it("shows no banner when the device cannot be read for the count", async () => {
      const api = setup([lightMissingState()], {
        "GET /api/v1/devices/zb": { status: 500, body: { error: "boom" } },
      });
      openRow(/Bindings/);
      await waitFor(() => expect(api.count("GET /api/v1/devices/zb")).toBe(1));
      await new Promise((r) => setTimeout(r, 20));
      expect(screen.queryByText(/new data point/)).toBeNull();
    });

    it("offers Add but never a banner for a door", async () => {
      const door = equipment("l", "Front door", "door", "garage", {
        orderBindings: lightMissingState().orderBindings,
      });
      const api = setup([door]);
      openRow(/Bindings/);
      await waitFor(() => expect(api.count("GET /api/v1/devices/zb")).toBe(1));
      await new Promise((r) => setTimeout(r, 20));
      expect(screen.queryByText(/new data point/)).toBeNull();
      expect(screen.getAllByRole("button", { name: "Add" })).toHaveLength(2);
    });

    it("adds a data binding from the dialog, the list changing without a reload", async () => {
      const api = setup([lightMissingState()], {
        [`POST ${EQ}/l/data-bindings`]: { status: 201, body: {} },
        [`GET ${EQ}`]: { body: [boundLight()] },
      });
      openRow(/Bindings/);
      fireEvent.click(screen.getAllByRole("button", { name: "Add" })[0]);
      fireEvent.click(await screen.findByRole("button", { name: /^ZBMINIR2/ }));
      fireEvent.click(await screen.findByRole("button", { name: /state/ }));
      fireEvent.click(
        within(screen.getByRole("dialog")).getByRole("button", { name: "Add binding" }),
      );
      await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
      expect(api.calls.find((c) => c.key === `POST ${EQ}/l/data-bindings`)!.body).toEqual({
        deviceDataId: "zb-state",
        alias: "state",
      });
      await waitFor(() => expect(screen.getByTestId("data-binding")).toBeTruthy());
    });
  });

  describe("delete", () => {
    it("deletes after the confirmation and goes to the list", async () => {
      const api = setup([boundLight()], { [`DELETE ${EQ}/l`]: { status: 204 } });
      fireEvent.click(screen.getByRole("button", { name: "Delete equipment" }));
      expect(window.confirm).toHaveBeenCalledWith(
        'Delete equipment "Garage light"? This cannot be undone.',
      );
      await waitFor(() => expect(window.location.hash).toBe("#/equipments"));
      expect(api.count(`DELETE ${EQ}/l`)).toBe(1);
    });

    it("sends nothing when cancelled, and shows a refusal", async () => {
      const api = setup([boundLight()], {
        [`DELETE ${EQ}/l`]: { status: 400, body: { error: "Cannot delete it" } },
      });
      (window.confirm as ReturnType<typeof vi.fn>).mockReturnValueOnce(false);
      fireEvent.click(screen.getByRole("button", { name: "Delete equipment" }));
      expect(api.count(`DELETE ${EQ}/l`)).toBe(0);
      fireEvent.click(screen.getByRole("button", { name: "Delete equipment" }));
      expect(await screen.findByText("Cannot delete it")).toBeTruthy();
      expect(window.location.hash).toBe("");
    });
  });
});

describe("DevicesSection", () => {
  const twoDevices = (): EquipmentWithDetails =>
    equipment("e", "Mixed", "sensor", "garage", {
      dataBindings: [
        dataBinding("temperature", "temperature", 1, {
          deviceId: "d1",
          deviceName: "Probe",
          equipmentId: "e",
        }),
        dataBinding("humidity", "humidity", 1, {
          deviceId: "d1",
          deviceName: "Probe",
          equipmentId: "e",
        }),
        dataBinding("occupancy", "motion", true, {
          deviceId: "d2",
          deviceName: "Motion",
          equipmentId: "e",
        }),
      ],
      orderBindings: [
        {
          id: "ob",
          equipmentId: "e",
          deviceOrderId: "o",
          alias: "state",
          deviceId: "d2",
          deviceName: "Motion",
          key: "state",
          type: "enum",
        },
      ],
    });

  it("collapsed shows the number of devices; opened, each with its link, last seen and counts", () => {
    useDevices.setState({
      devices: {
        d1: device("d1", "Probe", { lastSeen: new Date(Date.now() - 120_000).toISOString() }),
        d2: device("d2", "Motion", { lastSeen: null }),
      },
    });
    render(<DevicesSection equipment={twoDevices()} onChangeDevice={() => {}} />);
    expect(screen.getByRole("button", { name: /Devices/ }).textContent).toContain("2");
    expect(screen.queryByText("Probe")).toBeNull();
    openRow(/Devices/);
    expect(screen.getByText("Probe").closest("a")!.getAttribute("href")).toBe("#/devices/d1");
    expect(screen.getByText("Motion").closest("a")!.getAttribute("href")).toBe("#/devices/d2");
    expect(screen.getByText("2 data points")).toBeTruthy();
    expect(screen.getByText("1 data point, 1 order")).toBeTruthy();
    expect(screen.getByText(/ago/)).toBeTruthy();
    expect(screen.getByText("never")).toBeTruthy();
    expect(screen.getByRole("button", { name: "Change device" })).toBeTruthy();
    // Spec 069, R5: no middle dot and no em dash in what the page shows.
    expect(document.body.textContent).not.toMatch(/[\u00b7\u2014]/);
  });

  it("says No device with an Add button when nothing is bound", () => {
    const onChange = vi.fn();
    render(
      <DevicesSection
        equipment={equipment("e", "Empty", "sensor", "garage")}
        onChangeDevice={onChange}
      />,
    );
    openRow(/Devices/);
    expect(screen.getByText("No device associated.")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Add" }));
    expect(onChange).toHaveBeenCalled();
  });
});

describe("ChangeDeviceModal", () => {
  const routes = (extra: Record<string, Route | Route[]> = {}) => ({
    "GET /api/v1/devices": { body: [fixtures.zbminir2(), fixtures.voltageOnly()] },
    [`GET ${EQ}`]: { body: [] },
    [`DELETE ${EQ}/l/data-bindings/db-state`]: { status: 204 },
    [`DELETE ${EQ}/l/order-bindings/ob-l`]: { status: 204 },
    [`POST ${EQ}/l/data-bindings`]: { status: 201, body: {} },
    [`POST ${EQ}/l/order-bindings`]: { status: 201, body: {} },
    ...extra,
  });
  const mount = (extra: Record<string, Route | Route[]> = {}, eq = boundLight()) => {
    const api = mockApi(routes(extra));
    const onDone = vi.fn();
    const onClose = vi.fn();
    render(<ChangeDeviceModal equipment={eq} onDone={onDone} onClose={onClose} />);
    return { api, onDone, onClose };
  };
  const save = () => screen.getByRole("button", { name: "Save" }) as HTMLButtonElement;
  const tick = async (label: string) => fireEvent.click(await screen.findByLabelText(label));
  const writes = (api: ReturnType<typeof mockApi>) =>
    api.calls.filter((c) => /^(POST|DELETE)/.test(c.key)).map((c) => c.key.replace(EQ + "/l/", ""));

  it("deletes every old binding, then writes the plan, then closes", async () => {
    const { api, onDone } = mount();
    expect(screen.getByText("Existing bindings will be replaced.")).toBeTruthy();
    await tick("ZBMINIR2");
    fireEvent.click(save());
    await waitFor(() => expect(onDone).toHaveBeenCalled());
    expect(writes(api)).toEqual([
      "DELETE data-bindings/db-state",
      "DELETE order-bindings/ob-l",
      "POST data-bindings",
      "POST order-bindings",
    ]);
  });

  it("disables Save with nothing ticked", async () => {
    mount();
    await screen.findByLabelText("ZBMINIR2");
    expect(save().disabled).toBe(true);
  });

  it("disables Save when the devices ticked give nothing the type uses", async () => {
    mount();
    await screen.findByLabelText("ZBMINIR2");
    fireEvent.click(screen.getByRole("button", { name: "Show all devices" }));
    await tick("Voltage only");
    expect(save().disabled).toBe(true);
  });

  it("disables Save for a type without binding rules, and says it is completed binding by binding", async () => {
    mount({}, equipment("l", "Front screen", "display", "garage"));
    await screen.findByLabelText("ZBMINIR2");
    expect(screen.getByText("This type is completed binding by binding")).toBeTruthy();
    await tick("ZBMINIR2");
    expect(save().disabled).toBe(true);
  });

  it("stops at a refused POST: the text shown, the dialog open, no further request", async () => {
    const { api, onDone, onClose } = mount({
      [`POST ${EQ}/l/data-bindings`]: { status: 400, body: { error: "Too many data bindings" } },
    });
    await tick("ZBMINIR2");
    fireEvent.click(save());
    expect(await screen.findByText("Too many data bindings")).toBeTruthy();
    expect(writes(api)).toEqual([
      "DELETE data-bindings/db-state",
      "DELETE order-bindings/ob-l",
      "POST data-bindings",
    ]);
    expect(onDone).not.toHaveBeenCalled();
    expect(onClose).not.toHaveBeenCalled();
  });

  it("stops at a refused DELETE: the text shown, no POST", async () => {
    const { api, onDone } = mount({
      [`DELETE ${EQ}/l/data-bindings/db-state`]: { status: 400, body: { error: "Cannot remove" } },
    });
    await tick("ZBMINIR2");
    fireEvent.click(save());
    expect(await screen.findByText("Cannot remove")).toBeTruthy();
    expect(writes(api)).toEqual(["DELETE data-bindings/db-state"]);
    expect(onDone).not.toHaveBeenCalled();
  });
});

describe("EquipmentDetailPage, the types of spec 084", () => {
  it("gives a water heater and a water valve the on/off control of a light", () => {
    setup([waterHeater("w", "Boiler", "garage", true)]);
    expect(screen.getByText(/Water Heater, Garage/)).toBeTruthy();
    expect(screen.getByRole("heading", { level: 3, name: "Controls" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "On" })).toBeTruthy();
    cleanup();
    setup([waterValve("v", "Garden valve", "garage", false)]);
    expect(screen.getByText(/Water valve, Garage/)).toBeTruthy();
    expect(screen.getByRole("button", { name: "Off" })).toBeTruthy();
  });

  it("gives a heater its eco / comfort control, sending the relay's order", async () => {
    const api = setup([heater("h", "Radiator", "garage", true)], {
      "POST /api/v1/equipments/h/orders/state": { status: 204 },
    });
    expect(screen.getByText(/Electric Heater, Garage/)).toBeTruthy();
    expect(screen.getByText("Relay on")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Switch to comfort" }));
    await waitFor(() => expect(api.count("POST /api/v1/equipments/h/orders/state")).toBe(1));
    expect(api.calls.find((c) => c.key === "POST /api/v1/equipments/h/orders/state")!.body).toEqual(
      {
        value: "OFF",
      },
    );
  });

  it("shows no control for a disabled heater", () => {
    setup([{ ...heater("h", "Radiator", "garage", true), enabled: false }]);
    expect(screen.queryByRole("button", { name: "Switch to comfort" })).toBeNull();
  });
});
