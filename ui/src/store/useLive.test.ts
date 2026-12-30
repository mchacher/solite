import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  FakeWebSocket,
  asStandardUser,
  authTokens,
  storeSession,
  aggregate,
  homeRoutes,
  installFakeWebSocket,
  device,
  deviceWithData,
  mockApi,
  resetStores,
  zone,
} from "../test-utils";
import { connect, disconnect as disconnectLive, reconnectDelay, useLive } from "./useLive";
import { useAuth } from "./useAuth";
import { useZoneAggregation } from "./useZoneAggregation";
import { useDevices } from "./useDevices";
import { useDeviceDetail } from "./useDeviceDetail";
import { usePairing } from "./usePairing";
import { useSowel } from "./useSowel";
import { useSupervisor } from "./useSupervisor";
import { useEquipments } from "./useEquipments";
import { useClock } from "./useClock";
import { selectUpdateAvailable, useUpdateEvents } from "./useUpdateEvents";
import { fetchJSON } from "../api/client";

let api: ReturnType<typeof mockApi>;

beforeEach(() => {
  vi.useFakeTimers();
  vi.spyOn(Math, "random").mockReturnValue(0);
  installFakeWebSocket();
  api = mockApi(homeRoutes({ zones: [zone("root", "Home")] }));
});

afterEach(() => {
  resetStores();
  vi.useRealTimers();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

function setVisibility(state: "visible" | "hidden"): void {
  Object.defineProperty(document, "visibilityState", { value: state, configurable: true });
  document.dispatchEvent(new Event("visibilitychange"));
}

describe("live store", () => {
  it("connects to /ws with the subprotocol bearer.none", () => {
    connect();
    expect(FakeWebSocket.last.url).toBe(`ws://${window.location.host}/ws`);
    expect(FakeWebSocket.last.protocol).toEqual(["bearer.none"]);
    expect(useLive.getState().status).toBe("connecting");
  });

  it("subscribes to zones, equipments and devices when the socket opens, and the stores fetch", async () => {
    connect();
    FakeWebSocket.last.open();
    await vi.advanceTimersByTimeAsync(50);
    expect(useLive.getState().status).toBe("open");
    expect(FakeWebSocket.last.sent).toEqual([
      '{"type":"subscribe","topics":["zones","equipments","devices","recipes","modes","system"]}',
    ]);
    expect(api.count("GET /api/v1/zones")).toBe(1);
    expect(api.count("GET /api/v1/equipments")).toBe(1);
    expect(api.count("GET /api/v1/zones/aggregation")).toBe(1);
    expect(api.count("GET /api/v1/recipes")).toBe(1);
    expect(api.count("GET /api/v1/recipe-instances")).toBe(1);
  });

  it("a recipe.instance.* event reads the instances again, once for a burst", async () => {
    connect();
    FakeWebSocket.last.open();
    await vi.advanceTimersByTimeAsync(1500);
    expect(api.count("GET /api/v1/recipe-instances")).toBe(1); // the open's own read
    FakeWebSocket.last.receive([
      { type: "recipe.instance.state.changed" },
      { type: "recipe.instance.started" },
    ]);
    FakeWebSocket.last.receive({ type: "recipe.instance.error" });
    await vi.advanceTimersByTimeAsync(0);
    expect(api.count("GET /api/v1/recipe-instances")).toBe(2); // one, not three
    await vi.advanceTimersByTimeAsync(1000);
    expect(api.count("GET /api/v1/recipe-instances")).toBe(3); // the trailing one of the window
    await vi.advanceTimersByTimeAsync(1000);
    expect(api.count("GET /api/v1/recipe-instances")).toBe(3);
  });

  it("applies an array of events and a single event, and ignores what is not JSON", () => {
    connect();
    FakeWebSocket.last.open();
    const event = (zoneId: string, temperature: number) => ({
      type: "zone.data.changed",
      zoneId,
      aggregatedData: aggregate({ temperature }),
    });
    FakeWebSocket.last.receive([event("a", 1), event("b", 2)]);
    FakeWebSocket.last.receive(event("c", 3));
    FakeWebSocket.last.receive("this is not JSON");
    FakeWebSocket.last.receive('{"type":42}');
    FakeWebSocket.last.receive("[1, null, {}]");
    const data = useZoneAggregation.getState().data;
    expect(Object.keys(data).sort()).toEqual(["a", "b", "c"]);
    expect(data.b.temperature).toBe(2);
  });

  it("an attach or a detach by Sowel updates the link the card shows, and writes go through either way (spec 100)", async () => {
    const link = {
      attached: true,
      name: "Sowel",
      url: null,
      attachedAt: "2026-11-29T10:00:00.000Z",
    };
    api = mockApi({
      ...homeRoutes({ zones: [zone("root", "Home")] }),
      "GET /api/v1/system/sowel": [
        { body: link },
        { body: link },
        { body: { ...link, attached: false } },
      ],
      "POST /api/v1/zones": { status: 201, body: {} },
    });
    const write = () => fetchJSON("/api/v1/zones", { method: "POST", body: "{}" });
    connect();
    FakeWebSocket.last.open();
    await vi.advanceTimersByTimeAsync(0);
    // The reconnection's read found the box attached: the writes go through. Another tab attached
    // it, the event only repeats it; then the detach changes the card's state only.
    FakeWebSocket.last.receive({ type: "system.sowel.changed", attached: true });
    await vi.advanceTimersByTimeAsync(0);
    expect(useSowel.getState().link?.attached).toBe(true);
    await expect(write()).resolves.toBeDefined();
    FakeWebSocket.last.receive({ type: "system.sowel.changed", attached: false });
    await vi.advanceTimersByTimeAsync(0);
    expect(useSowel.getState().link?.attached).toBe(false);
    await expect(write()).resolves.toBeDefined();
  });

  it("the update events (spec 065) are kept for the Firmware update card", async () => {
    connect();
    FakeWebSocket.last.open();
    await vi.advanceTimersByTimeAsync(0);
    FakeWebSocket.last.receive({
      type: "system.update.available",
      current: "0.7.0",
      latest: "0.8.0",
      releaseUrl: "https://example.org/r",
    });
    expect(useUpdateEvents.getState().available).toBe("0.8.0");
    FakeWebSocket.last.receive({
      type: "system.update.progress",
      step: "writing",
      message: "Writing the update: 10 %",
    });
    expect(useUpdateEvents.getState().progress).toBe("Writing the update: 10 %");
    FakeWebSocket.last.receive({
      type: "system.update.error",
      error: "Truncated update",
      operation: "update",
    });
    expect(useUpdateEvents.getState().error).toBe("Truncated update");
    expect(useUpdateEvents.getState().progress).toBeNull();
  });

  it("the update events feed the version, the overlay and its failure (spec 068, R2)", async () => {
    connect();
    FakeWebSocket.last.open();
    await vi.advanceTimersByTimeAsync(0);
    FakeWebSocket.last.receive({
      type: "system.update.available",
      current: "0.7.0",
      latest: "0.8.0",
      releaseUrl: "https://example.org/r",
    });
    expect(useUpdateEvents.getState().version).toEqual({
      current: "0.7.0",
      latest: "0.8.0",
      updateAvailable: true,
      releaseUrl: "https://example.org/r",
    });
    // A progress with no click here (another browser's update) opens the overlay's state.
    expect(useUpdateEvents.getState().inProgress).toBe(false);
    FakeWebSocket.last.receive({
      type: "system.update.progress",
      step: "writing",
      message: "Writing the update: 10 %",
    });
    expect(useUpdateEvents.getState().inProgress).toBe(true);
    expect(useUpdateEvents.getState().operation).toBe("update");
    FakeWebSocket.last.receive({
      type: "system.update.error",
      error: "Truncated update",
      operation: "update",
    });
    expect(useUpdateEvents.getState().inProgress).toBe(false);
    expect(useUpdateEvents.getState().failure).toEqual({
      message: "Truncated update",
      operation: "update",
    });
    useUpdateEvents.getState().dismissFailure();
    expect(useUpdateEvents.getState().failure).toBeNull();
  });

  it("a release the box cannot install (minVersion above) is not available: no pill, no dot", () => {
    useUpdateEvents.getState().setVersion({
      current: "0.10.0",
      latest: "0.12.0",
      updateAvailable: false,
      releaseUrl: null,
    });
    expect(selectUpdateAvailable(useUpdateEvents.getState())).toBe(false);
    useUpdateEvents.getState().setVersion({
      current: "0.10.0",
      latest: "0.11.0",
      updateAvailable: true,
      releaseUrl: null,
    });
    expect(selectUpdateAvailable(useUpdateEvents.getState())).toBe(true);
  });

  it("zone and equipment events read the tree and the equipments again (spec 018)", async () => {
    connect();
    FakeWebSocket.last.open();
    await vi.advanceTimersByTimeAsync(1500);
    const zones = api.count("GET /api/v1/zones");
    const equipments = api.count("GET /api/v1/equipments");
    FakeWebSocket.last.receive({ type: "zone.created", zone: zone("g", "Garage", [], "root") });
    FakeWebSocket.last.receive({ type: "zone.updated", zone: zone("g", "Garage 2", [], "root") });
    FakeWebSocket.last.receive({ type: "zone.removed", zoneId: "g" });
    await vi.advanceTimersByTimeAsync(0);
    expect(api.count("GET /api/v1/zones")).toBe(zones + 3);
    FakeWebSocket.last.receive({ type: "equipment.created" });
    FakeWebSocket.last.receive({ type: "equipment.updated" });
    FakeWebSocket.last.receive({ type: "equipment.removed" });
    await vi.advanceTimersByTimeAsync(1500);
    expect(api.count("GET /api/v1/equipments")).toBeGreaterThan(equipments);
  });

  it("a reconnection reads the open device page again, with no spinner", async () => {
    api = mockApi({
      ...homeRoutes({ zones: [zone("root", "Home")] }),
      "GET /api/v1/devices/zb": { body: deviceWithData("zb", "ZBMINIR2", [["t", "temperature"]]) },
    });
    await useDeviceDetail.getState().load("zb");
    expect(api.count("GET /api/v1/devices/zb")).toBe(1);
    connect();
    FakeWebSocket.last.open();
    expect(useDeviceDetail.getState().loading).toBe(false);
    await vi.advanceTimersByTimeAsync(0);
    expect(api.count("GET /api/v1/devices/zb")).toBe(2);
  });

  it("reconnects after 1 s, 2 s, 4 s... capped at 30 s, and every open refetches", async () => {
    connect();
    FakeWebSocket.last.open();
    FakeWebSocket.last.drop();
    expect(useLive.getState().status).toBe("closed");
    for (const wait of [1000, 2000, 4000, 8000, 16000, 30000, 30000]) {
      const before = FakeWebSocket.instances.length;
      await vi.advanceTimersByTimeAsync(wait - 1);
      expect(FakeWebSocket.instances.length).toBe(before);
      await vi.advanceTimersByTimeAsync(1);
      expect(FakeWebSocket.instances.length).toBe(before + 1);
      FakeWebSocket.last.drop(); // refused: the next wait doubles
    }
    // An open resets the wait to 1 s and refetches.
    await vi.advanceTimersByTimeAsync(30000);
    FakeWebSocket.last.open();
    expect(useLive.getState().status).toBe("open");
    expect(api.count("GET /api/v1/zones")).toBe(2);
    FakeWebSocket.last.drop();
    const before = FakeWebSocket.instances.length;
    await vi.advanceTimersByTimeAsync(1000);
    expect(FakeWebSocket.instances.length).toBe(before + 1);
  });

  it("shows connecting for each attempt and closed for the wait between two (spec 037)", async () => {
    connect();
    FakeWebSocket.last.open();
    FakeWebSocket.last.drop();
    expect(useLive.getState().status).toBe("closed");
    await vi.advanceTimersByTimeAsync(1000); // the timer fires: a new socket
    expect(FakeWebSocket.instances.length).toBe(2);
    expect(useLive.getState().status).toBe("connecting");
    FakeWebSocket.last.drop(); // refused
    expect(useLive.getState().status).toBe("closed");
    await vi.advanceTimersByTimeAsync(2000);
    expect(useLive.getState().status).toBe("connecting");
    FakeWebSocket.last.open();
    expect(useLive.getState().status).toBe("open");
  });

  it("a standard user's start and reconnection send no read of the administrator's (spec 077)", async () => {
    asStandardUser();
    connect();
    FakeWebSocket.last.open();
    await vi.advanceTimersByTimeAsync(50);
    FakeWebSocket.last.drop();
    await vi.advanceTimersByTimeAsync(1000);
    FakeWebSocket.last.open();
    await vi.advanceTimersByTimeAsync(50);
    expect(api.count("GET /api/v1/zones")).toBe(2); // the reconnection did read the home
    for (const key of [
      "GET /api/v1/settings",
      "GET /api/v1/integrations/solite/permit-join",
      "GET /api/v1/plugins",
      "GET /api/v1/system/version",
      "GET /api/v1/system/resources",
      "GET /api/v1/system/supervisor",
    ]) {
      expect(api.count(key), key).toBe(0);
    }
    expect(api.count("GET /api/v1/system/timezone")).toBe(2);
  });

  it("reads the home settings and the time zone with the other stores, on every open (spec 037)", async () => {
    connect();
    FakeWebSocket.last.open();
    await vi.advanceTimersByTimeAsync(50);
    expect(api.count("GET /api/v1/settings")).toBe(1);
    expect(api.count("GET /api/v1/system/timezone")).toBe(1);
    FakeWebSocket.last.drop();
    await vi.advanceTimersByTimeAsync(1000);
    FakeWebSocket.last.open();
    await vi.advanceTimersByTimeAsync(50);
    expect(api.count("GET /api/v1/settings")).toBe(2);
    expect(api.count("GET /api/v1/system/timezone")).toBe(2);
  });

  it("adds the jitter of Sowel's client to each wait", async () => {
    vi.spyOn(Math, "random").mockReturnValue(0.5);
    expect(reconnectDelay(0)).toBe(1250);
    expect(reconnectDelay(1)).toBe(2250);
    expect(reconnectDelay(10)).toBe(30250);
    connect();
    FakeWebSocket.last.drop();
    await vi.advanceTimersByTimeAsync(1249);
    expect(FakeWebSocket.instances.length).toBe(1);
    await vi.advanceTimersByTimeAsync(1);
    expect(FakeWebSocket.instances.length).toBe(2);
    FakeWebSocket.last.drop();
    await vi.advanceTimersByTimeAsync(2249);
    expect(FakeWebSocket.instances.length).toBe(2);
    await vi.advanceTimersByTimeAsync(1);
    expect(FakeWebSocket.instances.length).toBe(3);
  });

  it("reconnects at once when the page becomes visible or the network is back, after a close", () => {
    connect();
    FakeWebSocket.last.open();
    FakeWebSocket.last.drop();
    expect(FakeWebSocket.instances.length).toBe(1);
    setVisibility("visible");
    expect(FakeWebSocket.instances.length).toBe(2);
    FakeWebSocket.last.drop();
    window.dispatchEvent(new Event("online"));
    expect(FakeWebSocket.instances.length).toBe(3);
  });

  it("does nothing when the page becomes visible while the socket is open or opening", () => {
    connect();
    setVisibility("visible");
    expect(FakeWebSocket.instances.length).toBe(1);
    FakeWebSocket.last.open();
    setVisibility("hidden");
    setVisibility("visible");
    window.dispatchEvent(new Event("online"));
    expect(FakeWebSocket.instances.length).toBe(1);
  });

  it("applies device.discovered, device.status_changed and device.removed, and marks the new one", () => {
    connect();
    FakeWebSocket.last.open();
    usePairing.getState().setPageOpen(true);
    FakeWebSocket.last.receive({ type: "device.discovered", device: device("a", "A") });
    expect(Object.keys(useDevices.getState().devices)).toEqual(["a"]);
    expect(usePairing.getState().newIds).toEqual(["a"]);
    FakeWebSocket.last.receive({
      type: "device.status_changed",
      deviceId: "a",
      deviceName: "A",
      status: "offline",
    });
    expect(useDevices.getState().devices.a.status).toBe("offline");
    expect(usePairing.getState().newIds).toEqual(["a"]);
    FakeWebSocket.last.receive({ type: "device.removed", deviceId: "a", deviceName: "A" });
    expect(useDevices.getState().devices).toEqual({});
  });

  it("moves a device's last seen on device.data.updated, as Sowel", () => {
    connect();
    FakeWebSocket.last.open();
    FakeWebSocket.last.receive({ type: "device.discovered", device: device("a", "A") });
    FakeWebSocket.last.receive({
      type: "device.data.updated",
      deviceId: "a",
      dataId: "d1",
      key: "temperature",
      value: 21,
      timestamp: "2026-12-10T18:00:12.000Z",
    });
    expect(useDevices.getState().devices.a.lastSeen).toBe("2026-12-10T18:00:12.000Z");
  });

  it("marks no device new while the Devices page is not open", () => {
    connect();
    FakeWebSocket.last.open();
    FakeWebSocket.last.receive({ type: "device.discovered", device: device("a", "A") });
    expect(Object.keys(useDevices.getState().devices)).toEqual(["a"]);
    expect(usePairing.getState().newIds).toEqual([]);
    usePairing.getState().setPageOpen(true);
    usePairing.getState().setPageOpen(false);
    FakeWebSocket.last.receive({ type: "device.discovered", device: device("b", "B") });
    expect(usePairing.getState().newIds).toEqual([]);
  });

  it("reads the devices and the pairing state again on every open", async () => {
    connect();
    FakeWebSocket.last.open();
    await vi.advanceTimersByTimeAsync(50);
    expect(api.count("GET /api/v1/devices")).toBe(1);
    expect(api.count("GET /api/v1/integrations/solite/permit-join")).toBe(1);
    FakeWebSocket.last.drop();
    await vi.advanceTimersByTimeAsync(1000);
    FakeWebSocket.last.open();
    await vi.advanceTimersByTimeAsync(50);
    expect(api.count("GET /api/v1/devices")).toBe(2);
    expect(api.count("GET /api/v1/integrations/solite/permit-join")).toBe(2);
  });
});

describe("live store, token (spec 029)", () => {
  it("offers bearer.none then bearer.<access token>", () => {
    storeSession("access-0", "refresh-0");
    connect();
    expect(FakeWebSocket.last.protocol).toEqual(["bearer.none", "bearer.access-0"]);
  });

  it("a close 4001 asks for a refresh, then reconnects with the new token", async () => {
    storeSession("access-0", "refresh-0");
    api = mockApi({
      ...homeRoutes({ zones: [zone("root", "Home")] }),
      "POST /api/v1/auth/refresh": { body: authTokens("access-1", "refresh-1") },
    });
    connect();
    FakeWebSocket.last.open();
    FakeWebSocket.last.drop(4001);
    await vi.advanceTimersByTimeAsync(0);
    expect(api.count("POST /api/v1/auth/refresh")).toBe(1);
    expect(FakeWebSocket.instances.length).toBe(2); // at once, not after the backoff
    expect(FakeWebSocket.last.protocol).toEqual(["bearer.none", "bearer.access-1"]);
  });

  it("a close 4001 with a refused refresh ends the session and does not reconnect", async () => {
    storeSession("access-0", "refresh-0");
    useAuth.setState({ isAuthenticated: true, loading: false, setupRequired: false });
    api = mockApi({ "POST /api/v1/auth/refresh": { status: 401 } });
    connect();
    FakeWebSocket.last.open();
    FakeWebSocket.last.drop(4001);
    await vi.advanceTimersByTimeAsync(60_000);
    expect(useAuth.getState().isAuthenticated).toBe(false);
    expect(FakeWebSocket.instances.length).toBe(1);
  });

  it("a second 4001 before any open backs off instead of looping", async () => {
    storeSession("access-0", "refresh-0");
    api = mockApi({ "POST /api/v1/auth/refresh": { body: authTokens("access-1", "refresh-1") } });
    connect();
    FakeWebSocket.last.drop(4001);
    await vi.advanceTimersByTimeAsync(0);
    expect(FakeWebSocket.instances.length).toBe(2);
    FakeWebSocket.last.drop(4001);
    await vi.advanceTimersByTimeAsync(0);
    expect(api.count("POST /api/v1/auth/refresh")).toBe(1);
    expect(FakeWebSocket.instances.length).toBe(2);
    await vi.advanceTimersByTimeAsync(1000);
    expect(FakeWebSocket.instances.length).toBe(3);
  });

  describe("the supervisor's status (spec 092)", () => {
    const ROUTE = "GET /api/v1/system/supervisor";
    const answer = (mode: string) => ({
      body: {
        mode,
        bootCause: "panic",
        lastIncident: "panic",
        restartsLastHour: 3,
        restartsLastDay: 3,
      },
    });
    const reopen = async () => {
      FakeWebSocket.last.drop();
      await vi.advanceTimersByTimeAsync(1000);
      FakeWebSocket.last.open();
      await vi.advanceTimersByTimeAsync(0);
    };

    it("an administrator reads it at each open, and the answer changing removes the banner", async () => {
      api = mockApi({
        ...homeRoutes({ zones: [zone("root", "Home")] }),
        [ROUTE]: [answer("safe"), answer("normal")],
      });
      connect();
      FakeWebSocket.last.open();
      await vi.advanceTimersByTimeAsync(0);
      expect(api.count(ROUTE)).toBe(1);
      expect(useSupervisor.getState().status?.mode).toBe("safe");
      await reopen();
      expect(api.count(ROUTE)).toBe(2);
      expect(useSupervisor.getState().status?.mode).toBe("normal");
    });

    it("a reopening whose read fails keeps the previous status", async () => {
      api = mockApi({
        ...homeRoutes({ zones: [zone("root", "Home")] }),
        [ROUTE]: [answer("safe"), { status: 500, body: { error: "Internal" } }],
      });
      connect();
      FakeWebSocket.last.open();
      await vi.advanceTimersByTimeAsync(0);
      await reopen();
      expect(api.count(ROUTE)).toBe(2);
      expect(useSupervisor.getState().status?.mode).toBe("safe");
    });

    it("fills the attached link and the status at the same open", async () => {
      api = mockApi({
        ...homeRoutes({ zones: [zone("root", "Home")] }),
        [ROUTE]: answer("safe"),
        "GET /api/v1/system/sowel": {
          body: {
            attached: true,
            name: "Sowel",
            url: null,
            attachedAt: "2026-11-29T10:00:00.000Z",
          },
        },
      });
      connect();
      FakeWebSocket.last.open();
      await vi.advanceTimersByTimeAsync(0);
      expect(useSowel.getState().link?.attached).toBe(true);
      expect(useSupervisor.getState().status?.mode).toBe("safe");
    });
  });
});

describe("the live connection of a box that says no, or says nothing", () => {
  it("a box in safe mode that serves no home (1013 too) is not said to have too many screens", async () => {
    connect();
    FakeWebSocket.last.open(false);
    FakeWebSocket.last.drop(1013, "Home not loaded");
    expect(useLive.getState()).toMatchObject({ status: "closed", busy: false });
  });

  it("a 5th screen (1013 right after opening) waits longer each time and reads nothing", async () => {
    connect();
    for (const wait of [1000, 2000, 4000, 8000, 16000]) {
      const count = FakeWebSocket.instances.length;
      FakeWebSocket.last.open(false);
      FakeWebSocket.last.drop(1013);
      await vi.advanceTimersByTimeAsync(wait - 1);
      expect(FakeWebSocket.instances.length).toBe(count);
      await vi.advanceTimersByTimeAsync(1);
      expect(FakeWebSocket.instances.length).toBe(count + 1);
    }
    expect(api.count("GET /api/v1/equipments")).toBe(0);
    expect(useLive.getState().busy).toBe(true);
    FakeWebSocket.last.open();
    await vi.advanceTimersByTimeAsync(0);
    expect(useLive.getState()).toMatchObject({ status: "open", busy: false });
    expect(api.count("GET /api/v1/equipments")).toBe(1);
  });

  it("a socket that lasted counts as accepted, even with no welcome", async () => {
    connect();
    FakeWebSocket.last.open(false);
    await vi.advanceTimersByTimeAsync(10_000);
    expect(useLive.getState().status).toBe("open");
    expect(api.count("GET /api/v1/equipments")).toBe(1);
  });

  it("a passing refusal of the refresh on a 4001 is tried again", async () => {
    storeSession("access-0", "refresh-0");
    api = mockApi({
      ...homeRoutes({ zones: [zone("root", "Home")] }),
      "POST /api/v1/auth/refresh": [
        { status: 503, body: { error: "Busy" } },
        { body: authTokens("access-1", "refresh-1") },
      ],
    });
    connect();
    FakeWebSocket.last.open(false);
    FakeWebSocket.last.drop(4001);
    await vi.advanceTimersByTimeAsync(1000);
    expect(FakeWebSocket.instances.length).toBe(2);
    FakeWebSocket.last.open(false);
    FakeWebSocket.last.drop(4001);
    await vi.advanceTimersByTimeAsync(0);
    expect(api.count("POST /api/v1/auth/refresh")).toBe(2);
    expect(FakeWebSocket.last.protocol).toEqual(["bearer.none", "bearer.access-1"]);
  });

  const visibility = (state: string) => {
    Object.defineProperty(document, "visibilityState", { value: state, configurable: true });
    document.dispatchEvent(new Event("visibilitychange"));
  };

  it("a page that wakes up on a silent socket replaces it", async () => {
    connect();
    FakeWebSocket.last.open();
    const first = FakeWebSocket.last;
    await vi.advanceTimersByTimeAsync(0);
    visibility("hidden");
    await vi.advanceTimersByTimeAsync(60_000);
    visibility("visible");
    await vi.advanceTimersByTimeAsync(0);
    expect(api.count("GET /api/v1/equipments")).toBe(2);
    expect(JSON.parse(first.sent.at(-1) ?? "{}")).toEqual({ type: "ping" });
    await vi.advanceTimersByTimeAsync(5000);
    expect(FakeWebSocket.last).not.toBe(first);
    expect(first.readyState).toBe(FakeWebSocket.CLOSED);
  });

  it("a socket that answers the probe stays; a page restored from the cache probes too", async () => {
    connect();
    FakeWebSocket.last.open();
    const first = FakeWebSocket.last;
    window.dispatchEvent(new Event("pageshow"));
    expect(JSON.parse(first.sent.at(-1) ?? "{}")).toEqual({ type: "ping" });
    first.receive([{ type: "pong" }]);
    await vi.advanceTimersByTimeAsync(60_000);
    expect(FakeWebSocket.last).toBe(first);
  });

  it("a read refused twice after a reconnection is tried again", async () => {
    const busy = { status: 503, body: { error: "Busy" } };
    api = mockApi({
      ...homeRoutes({ zones: [zone("root", "Home")] }),
      "GET /api/v1/zones/aggregation": [busy, busy, { body: { root: { lightsOn: 7 } } }],
    });
    connect();
    FakeWebSocket.last.open();
    await vi.advanceTimersByTimeAsync(10_000);
    expect(useZoneAggregation.getState().data.root).toEqual({ lightsOn: 7 });
    expect(api.count("GET /api/v1/zones")).toBe(1);
  });

  it("gives up after a bounded number of tries", async () => {
    api = mockApi({
      ...homeRoutes({ zones: [zone("root", "Home")] }),
      "GET /api/v1/zones/aggregation": { status: 503, body: { error: "Busy" } },
    });
    connect();
    FakeWebSocket.last.open();
    await vi.advanceTimersByTimeAsync(600_000);
    const asked = api.count("GET /api/v1/zones/aggregation");
    expect(asked).toBeLessThanOrEqual(14);
    await vi.advanceTimersByTimeAsync(600_000);
    expect(api.count("GET /api/v1/zones/aggregation")).toBe(asked);
  });

  it("reads three at a time, so an order finds a free worker on the box", () => {
    let waiting = 0;
    vi.stubGlobal("fetch", () => {
      waiting++;
      return new Promise<Response>(() => {});
    });
    connect();
    FakeWebSocket.last.open();
    expect(waiting).toBe(3);
  });
});

describe("the box's clock", () => {
  it("is read at the opening, and again until it is set", async () => {
    api = mockApi({
      ...homeRoutes({ zones: [zone("root", "Home")] }),
      "GET /api/v1/health": [
        { body: { version: "1", clockSet: false } },
        { body: { status: "ok" } },
        { body: { version: "1" } },
      ],
    });
    connect();
    FakeWebSocket.last.open();
    await vi.advanceTimersByTimeAsync(0);
    expect(useClock.getState().waiting).toBe(true);
    // A stranger's answer (the token expired) says nothing: the line stays, the tokens are renewed.
    storeSession();
    await vi.advanceTimersByTimeAsync(30_000);
    expect(useClock.getState().waiting).toBe(true);
    expect(api.count("POST /api/v1/auth/refresh")).toBe(1);
    await vi.advanceTimersByTimeAsync(30_000);
    expect(useClock.getState().waiting).toBe(false);
    await vi.advanceTimersByTimeAsync(120_000);
    expect(api.count("GET /api/v1/health")).toBe(3);
  });

  it("is not read any more once logged out, even by an answer on its way", async () => {
    api = mockApi({
      ...homeRoutes({ zones: [zone("root", "Home")] }),
      "GET /api/v1/health": { body: { version: "1", clockSet: false } },
    });
    connect();
    FakeWebSocket.last.open();
    await vi.advanceTimersByTimeAsync(0);
    expect(useClock.getState().waiting).toBe(true);
    const late = useClock.getState().fetch();
    disconnectLive();
    await late;
    expect(useClock.getState().waiting).toBe(false);
    const asked = api.count("GET /api/v1/health");
    await vi.advanceTimersByTimeAsync(600_000);
    expect(api.count("GET /api/v1/health")).toBe(asked);
  });
});

describe("a token refresh that meets a busy box on wake", () => {
  it("ends no session and loses no read", async () => {
    storeSession("access-0", "refresh-0");
    connect();
    FakeWebSocket.last.open();
    await vi.advanceTimersByTimeAsync(100);
    setVisibility("hidden");
    await vi.advanceTimersByTimeAsync(60_000);
    const expired = { status: 401, body: { error: "Invalid or expired token" } };
    api = mockApi({
      ...homeRoutes({ zones: [zone("root", "Home")] }),
      "GET /api/v1/zones": [expired, { body: [] }],
      "GET /api/v1/equipments": [expired, { body: [] }],
      "GET /api/v1/zones/aggregation": [expired, { body: { root: { lightsOn: 7 } } }],
      "POST /api/v1/auth/refresh": [
        { status: 503, body: { error: "Busy" } },
        { body: authTokens("access-1", "refresh-1") },
      ],
    });
    setVisibility("visible");
    await vi.advanceTimersByTimeAsync(0);
    FakeWebSocket.last.receive([{ type: "pong" }]);
    expect(useEquipments.getState().error).not.toBe("Your session has ended. Sign in again.");
    await vi.advanceTimersByTimeAsync(10_000);
    expect(useZoneAggregation.getState().data.root).toEqual({ lightsOn: 7 });
    expect(useEquipments.getState().error).toBeNull();
  });
});
