import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  FakeWebSocket,
  aggregate,
  homeRoutes,
  installFakeWebSocket,
  light,
  device,
  fixtures,
  mockApi,
  resetStores,
  zone,
} from "../test-utils";
import { connect } from "./useLive";
import { computeBindingPlan } from "../components/equipments/bindingUtils";
import { useEquipments } from "./useEquipments";
import { useDevices } from "./useDevices";
import { useZoneAggregation } from "./useZoneAggregation";
import { useZones } from "./useZones";
import { useSupervisor } from "./useSupervisor";

beforeEach(() => {
  vi.useFakeTimers();
  installFakeWebSocket();
});

afterEach(async () => {
  // Lets the 1 s window of the coalesced refetch close.
  await vi.advanceTimersByTimeAsync(2000);
  resetStores();
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

describe("stores", () => {
  it("zone.data.changed replaces the aggregate of that zone only", async () => {
    mockApi(
      homeRoutes({
        zones: [zone("root", "Home")],
        aggregation: { a: aggregate({ temperature: 10 }), b: aggregate({ temperature: 20 }) },
      }),
    );
    connect();
    FakeWebSocket.last.open();
    await vi.advanceTimersByTimeAsync(0);
    FakeWebSocket.last.receive({
      type: "zone.data.changed",
      zoneId: "a",
      aggregatedData: aggregate({ temperature: 11.5 }),
    });
    const data = useZoneAggregation.getState().data;
    expect(data.a.temperature).toBe(11.5);
    expect(data.b.temperature).toBe(20);
  });

  it("equipment.data.changed updates the value of the binding with that alias", async () => {
    mockApi(
      homeRoutes({ zones: [zone("root", "Home")], equipments: [light("l", "Light", "z", false)] }),
    );
    connect();
    FakeWebSocket.last.open();
    await vi.advanceTimersByTimeAsync(0);
    const before = useEquipments.getState().equipments[0].dataBindings[0];
    expect(before.value).toBe(false);
    FakeWebSocket.last.receive([
      { type: "equipment.data.changed", equipmentId: "l", alias: "state", value: true },
    ]);
    const after = useEquipments.getState().equipments[0].dataBindings[0];
    expect(after.value).toBe(true);
    expect(after.lastUpdated).not.toBeNull();
  });

  it("equipment.created twice in a burst makes one refetch at once, the rest coalesced", async () => {
    const api = mockApi(homeRoutes({ zones: [zone("root", "Home")] }));
    connect();
    FakeWebSocket.last.open();
    await vi.advanceTimersByTimeAsync(0);
    expect(api.count("GET /api/v1/equipments")).toBe(1); // the open's own fetch
    await vi.advanceTimersByTimeAsync(1500);
    FakeWebSocket.last.receive([{ type: "equipment.created" }, { type: "equipment.created" }]);
    FakeWebSocket.last.receive({ type: "equipment.updated" });
    await vi.advanceTimersByTimeAsync(0);
    expect(api.count("GET /api/v1/equipments")).toBe(2); // one, not three
    await vi.advanceTimersByTimeAsync(999);
    expect(api.count("GET /api/v1/equipments")).toBe(2);
    await vi.advanceTimersByTimeAsync(1);
    expect(api.count("GET /api/v1/equipments")).toBe(3); // the trailing one of the window
  });

  it("useDevices follows add, remove and status in pairing order", () => {
    const { addDevice, removeDevice, updateDeviceStatus } = useDevices.getState();
    addDevice(device("a", "A"));
    addDevice(device("b", "B"));
    expect(Object.keys(useDevices.getState().devices)).toEqual(["a", "b"]);
    updateDeviceStatus("b", "offline");
    expect(useDevices.getState().devices.b.status).toBe("offline");
    removeDevice("a");
    expect(Object.keys(useDevices.getState().devices)).toEqual(["b"]);
  });

  it("useDevices.updateDeviceName sends the name only, and puts the old one back when refused", async () => {
    const api = mockApi({
      "PUT /api/v1/devices/a": [{ body: {} }, { status: 404, body: { error: "Device not found" } }],
    });
    useDevices.getState().addDevice(device("a", "A"));
    await useDevices.getState().updateDeviceName("a", "B");
    expect(api.calls.map((c) => c.body)).toEqual([{ name: "B" }]);
    await expect(useDevices.getState().updateDeviceName("a", "C")).rejects.toThrow(
      "Device not found",
    );
    expect(useDevices.getState().devices.a.name).toBe("B");
    expect("updateDeviceZone" in useDevices.getState()).toBe(false);
  });

  it("useZones.createZone posts, then reads the tree again; a refusal throws and leaves the tree", async () => {
    const api = mockApi({
      ...homeRoutes({ zones: [zone("root", "Home")] }),
      "POST /api/v1/zones": [
        { status: 201, body: zone("g", "Garage", [], "root") },
        { status: 400, body: { error: "Too many zones (32)" } },
      ],
    });
    useZones.setState({ tree: [zone("root", "Home")] });
    const created = await useZones.getState().createZone({ name: "Garage", parentId: "root" });
    expect(created.id).toBe("g");
    expect(api.count("GET /api/v1/zones")).toBe(1);
    const tree = useZones.getState().tree;
    await expect(useZones.getState().createZone({ name: "More" })).rejects.toThrow(
      "Too many zones (32)",
    );
    expect(api.count("GET /api/v1/zones")).toBe(1);
    expect(useZones.getState().tree).toBe(tree);
  });

  it("useZones.updateZone and deleteZone read the tree again; a refusal throws", async () => {
    const api = mockApi({
      ...homeRoutes({ zones: [zone("root", "Home")] }),
      "PUT /api/v1/zones/g": { body: {} },
      "DELETE /api/v1/zones/g": {
        status: 400,
        body: { error: "Cannot delete zone with 1 equipment. Remove or move them first." },
      },
    });
    await useZones.getState().updateZone("g", { name: "Garage 2" });
    expect(api.count("GET /api/v1/zones")).toBe(1);
    await expect(useZones.getState().deleteZone("g")).rejects.toThrow(/Cannot delete zone/);
    expect(api.count("GET /api/v1/zones")).toBe(1);
  });

  it("useEquipments create, update and delete read the list again; a refusal throws", async () => {
    const api = mockApi({
      ...homeRoutes({ zones: [zone("root", "Home")] }),
      "POST /api/v1/equipments": [
        { status: 201, body: light("l", "Light", "root", false) },
        { status: 400, body: { error: "Too many equipments (64)" } },
      ],
      "PUT /api/v1/equipments/l": { body: {} },
      "DELETE /api/v1/equipments/l": { status: 204 },
    });
    const data = { name: "Light", type: "light_onoff" as const, zoneId: "root" };
    await useEquipments.getState().createEquipment(data);
    expect(api.count("GET /api/v1/equipments")).toBe(1);
    await useEquipments.getState().updateEquipment("l", { name: "Lamp" });
    expect(api.count("GET /api/v1/equipments")).toBe(2);
    await useEquipments.getState().deleteEquipment("l");
    expect(api.count("GET /api/v1/equipments")).toBe(3);
    await expect(useEquipments.getState().createEquipment(data)).rejects.toThrow(
      "Too many equipments (64)",
    );
    expect(api.count("GET /api/v1/equipments")).toBe(3);
  });

  it("useEquipments.createWithBindings sends the plan after the equipment, then reads the list", async () => {
    const api = mockApi({
      ...homeRoutes({ zones: [zone("root", "Home")] }),
      "POST /api/v1/equipments": { status: 201, body: light("l", "Light", "root", false) },
      "POST /api/v1/equipments/l/data-bindings": { status: 201, body: {} },
      "POST /api/v1/equipments/l/order-bindings": { status: 201, body: {} },
    });
    const plan = computeBindingPlan([fixtures.zbminir2()], "light_onoff");
    await useEquipments
      .getState()
      .createWithBindings({ name: "Light", type: "light_onoff", zoneId: "root" }, plan);
    expect(api.calls.map((c) => c.key)).toEqual([
      "POST /api/v1/equipments",
      "POST /api/v1/equipments/l/data-bindings",
      "POST /api/v1/equipments/l/order-bindings",
      "GET /api/v1/equipments",
    ]);
  });

  it("useEquipments.createWithBindings deletes the equipment when a binding is refused", async () => {
    const api = mockApi({
      ...homeRoutes({ zones: [zone("root", "Home")] }),
      "POST /api/v1/equipments": { status: 201, body: light("l", "Light", "root", false) },
      "POST /api/v1/equipments/l/data-bindings": {
        status: 404,
        body: { error: "DeviceData not found: zb-state" },
      },
      "DELETE /api/v1/equipments/l": { status: 204 },
    });
    const plan = computeBindingPlan([fixtures.zbminir2()], "light_onoff");
    await expect(
      useEquipments
        .getState()
        .createWithBindings({ name: "Light", type: "light_onoff", zoneId: "root" }, plan),
    ).rejects.toThrow("DeviceData not found: zb-state");
    expect(api.count("DELETE /api/v1/equipments/l")).toBe(1);
    expect(api.count("POST /api/v1/equipments/l/order-bindings")).toBe(0);
  });

  it("useEquipments.createWithBindings throws the binding's text when the delete is refused too", async () => {
    const api = mockApi({
      ...homeRoutes({ zones: [zone("root", "Home")] }),
      "POST /api/v1/equipments": { status: 201, body: light("l", "Light", "root", false) },
      "POST /api/v1/equipments/l/data-bindings": { status: 503, body: { error: "Busy" } },
      "DELETE /api/v1/equipments/l": { status: 500, body: { error: "disk error" } },
    });
    const plan = computeBindingPlan([fixtures.zbminir2()], "light_onoff");
    await expect(
      useEquipments
        .getState()
        .createWithBindings({ name: "Light", type: "light_onoff", zoneId: "root" }, plan),
    ).rejects.toThrow("Busy");
    expect(api.count("GET /api/v1/equipments")).toBe(1);
  });
});

describe("useSupervisor (spec 092)", () => {
  const SAFE = {
    mode: "safe",
    bootCause: "panic",
    lastIncident: "panic",
    restartsLastHour: 3,
    restartsLastDay: 3,
  };
  const ROUTE = "GET /api/v1/system/supervisor";

  it("fetch() keeps the answer", async () => {
    mockApi({ [ROUTE]: { body: SAFE } });
    await useSupervisor.getState().fetch();
    expect(useSupervisor.getState().status).toEqual(SAFE);
  });

  it.each([403, 404, 500])(
    "a read that fails with %s after a good one keeps the last status and does not throw",
    async (code) => {
      mockApi({ [ROUTE]: [{ body: SAFE }, { status: code, body: { error: "no" } }] });
      await useSupervisor.getState().fetch();
      await expect(useSupervisor.getState().fetch()).resolves.toBeUndefined();
      expect(useSupervisor.getState().status).toEqual(SAFE);
    },
  );

  it("a network error after a good read keeps the last status", async () => {
    mockApi({ [ROUTE]: { body: SAFE } });
    await useSupervisor.getState().fetch();
    vi.stubGlobal(
      "fetch",
      vi.fn(async () => {
        throw new TypeError("network");
      }),
    );
    await expect(useSupervisor.getState().fetch()).resolves.toBeUndefined();
    expect(useSupervisor.getState().status).toEqual(SAFE);
  });

  it("a 401 after a good read keeps the last status and does not throw", async () => {
    mockApi({
      [ROUTE]: [{ body: SAFE }, { status: 401, body: { error: "Authentication required" } }],
    });
    await useSupervisor.getState().fetch();
    await expect(useSupervisor.getState().fetch()).resolves.toBeUndefined();
    expect(useSupervisor.getState().status).toEqual(SAFE);
  });

  it("a read that fails with no earlier read leaves the status null", async () => {
    mockApi({ [ROUTE]: { status: 404, body: { error: "Not found" } } });
    await useSupervisor.getState().fetch();
    expect(useSupervisor.getState().status).toBeNull();
  });
});

describe("an HTTP answer older than a live event", () => {
  /** A `fetch` whose answers the test gives, in the order it wants. */
  function heldFetch() {
    const waiting: ((body: unknown) => void)[] = [];
    vi.stubGlobal(
      "fetch",
      () =>
        new Promise<Response>((resolve) => {
          waiting.push((body) => resolve(new Response(JSON.stringify(body), { status: 200 })));
        }),
    );
    return waiting;
  }
  const value = () => useEquipments.getState().equipments[0].dataBindings[0].value;

  it("does not undo an equipment's value and status", async () => {
    const off = light("l", "Lamp", "z", false);
    useEquipments.setState({ equipments: [off] });
    const answers = heldFetch();
    const read = useEquipments.getState().fetchEquipments();
    useEquipments.getState().handleEquipmentDataChanged("l", "state", true);
    answers[0]([off]);
    await read;
    expect(value()).toBe(true);
  });

  it("does not overwrite a newer read", async () => {
    const answers = heldFetch();
    const older = useEquipments.getState().fetchEquipments();
    const newer = useEquipments.getState().fetchEquipments();
    answers[1]([light("l", "Lamp", "z", true)]);
    await newer;
    answers[0]([light("l", "Lamp", "z", false)]);
    await older;
    expect(value()).toBe(true);
    expect(useEquipments.getState().loading).toBe(false);
  });

  it("does not undo a room's aggregate", async () => {
    const answers = heldFetch();
    const read = useZoneAggregation.getState().fetchAggregation();
    useZoneAggregation.getState().handleZoneDataChanged("z", aggregate({ lightsOn: 1 }));
    answers[0]({ z: aggregate({ lightsOn: 0 }) });
    await read;
    expect(useZoneAggregation.getState().data.z.lightsOn).toBe(1);
  });

  it("does not bring a removed device back, nor lose a discovered one", async () => {
    useDevices.setState({ devices: { a: device("a", "A") } });
    const answers = heldFetch();
    const read = useDevices.getState().fetchDevices();
    useDevices.getState().removeDevice("a");
    useDevices.getState().addDevice(device("b", "B"));
    answers[0]([device("a", "A")]);
    await read;
    expect(Object.keys(useDevices.getState().devices)).toEqual(["b"]);
  });

  it("a device that goes offline keeps the time it was last heard", () => {
    useDevices.setState({ devices: { a: device("a", "A", { lastSeen: "2026-12-01T00:00:00Z" }) } });
    useDevices.getState().updateDeviceStatus("a", "offline");
    expect(useDevices.getState().devices.a.lastSeen).toBe("2026-12-01T00:00:00Z");
  });
});
