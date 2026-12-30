// Solite's own file: the live connection to the host's `/ws` (spec 013), written for the
// topics the screen needs. Sowel's ui/src/store/useWebSocket.ts is a monolith of 645 lines that
// imports 11 stores; this one keeps its behaviour (subprotocol, batched events, reconnection with
// backoff and jitter, refetch on every accepted link, reconnection and probe of the socket when the
// page comes back) and nothing else. A link is accepted at the host's `connected` message, not at
// the handshake: the box refuses a token or a 5th screen after it.
import { create } from "zustand";
import type { Device, DeviceStatus, EquipmentStatus, Zone, ZoneAggregatedData } from "../types";
import { useDeviceDetail } from "./useDeviceDetail";
import { useDevices } from "./useDevices";
import { usePairing } from "./usePairing";
import { useEquipments } from "./useEquipments";
import { useZoneAggregation } from "./useZoneAggregation";
import { useZones } from "./useZones";
import { useHomeSettings } from "./useHomeSettings";
import { useSowel } from "./useSowel";
import { useSupervisor } from "./useSupervisor";
import { useUpdateEvents } from "./useUpdateEvents";
import { useTimezone } from "./useTimezone";
import { useRecipes } from "./useRecipes";
import { useModes } from "./useModes";
import { coalesceCalls } from "../lib/coalesce-calls";
import { getAccessToken, unansweredReads } from "../api/client";
import { hasSession, useAuth } from "./useAuth";
import { useClock } from "./useClock";

/** What the screen is subscribed to. */
const TOPICS = ["zones", "equipments", "devices", "recipes", "modes", "system"];
/**
 * The subprotocols offered (spec 029, R5): `bearer.none`, the one the box echoes, then
 * `bearer.<access token>`, which the host reads for the token.
 */
function subprotocols(): string[] {
  const token = getAccessToken();
  return token ? ["bearer.none", `bearer.${token}`] : ["bearer.none"];
}
/** The close code of a missing or refused token (Sowel's). */
const CLOSE_UNAUTHORIZED = 4001;
/** The close code of a seat refused: four screens are connected... */
const CLOSE_TRY_AGAIN_LATER = 1013;
/** ...or, with this reason, of a box in safe mode that serves no home: not a matter of screens. */
const REASON_NOT_LOADED = "Home not loaded";
const MAX_RECONNECT_DELAY = 30_000;
/** A socket still open after this long counts as accepted, with no `connected` heard. */
const ACCEPTED_AFTER_MS = 10_000;
/** Hidden at least this long: the stores are read again on return (Sowel's). */
const RESYNC_AFTER_HIDDEN_MS = 30_000;
/** A socket silent this long after a ping is dead (Sowel's). */
const PROBE_TIMEOUT_MS = 5_000;
/** The box answers four requests at once: one stays free for an order. */
const READS_AT_ONCE = 3;
/** The waits before the reads that got no answer are tried again; past the last, given up. */
const READ_AGAIN_MS = [2000, 4000, 8000, 16_000, 30_000];

export type LiveStatus = "connecting" | "open" | "closed";

interface LiveState {
  status: LiveStatus;
  /** The last socket was refused for want of a free seat. */
  busy: boolean;
}

/** The events of Sowel's `EngineEvent` (ui/src/types.ts) that the screen applies. */
type LiveEvent =
  | { type: "zone.created" | "zone.updated"; zone: Zone }
  | { type: "zone.removed"; zoneId: string }
  | {
      type:
        "mode.created" | "mode.updated" | "mode.removed" | "mode.activated" | "mode.deactivated";
    }
  | { type: "zone.data.changed"; zoneId: string; aggregatedData: ZoneAggregatedData }
  | { type: "equipment.created" | "equipment.updated" | "equipment.removed" }
  | { type: "equipment.data.changed"; equipmentId: string; alias: string; value: unknown }
  | { type: "equipment.status.changed"; equipmentId: string; newStatus: EquipmentStatus }
  | { type: "device.discovered"; device: Device }
  | {
      type: "device.data.updated";
      deviceId: string;
      dataId: string;
      key: string;
      value: unknown;
      timestamp: string;
    }
  | { type: "device.removed"; deviceId: string }
  | { type: "device.status_changed"; deviceId: string; status: DeviceStatus }
  | {
      type:
        | "recipe.instance.created"
        | "recipe.instance.removed"
        | "recipe.instance.started"
        | "recipe.instance.stopped"
        | "recipe.instance.state.changed"
        | "recipe.instance.error";
    }
  /** Solite's own (spec 064): the box was attached to a Sowel or detached. */
  | { type: "system.sowel.changed"; attached: boolean }
  /** Sowel's own (spec 065): a release found, a step of an update, an update that failed. */
  | { type: "system.update.available"; current: string; latest: string; releaseUrl: string }
  | { type: "system.update.progress"; step: string; message: string }
  | { type: "system.update.error"; error: string; operation: "update" | "restart" };

export const useLive = create<LiveState>(() => ({ status: "connecting", busy: false }));

let socket: WebSocket | null = null;
let timer: ReturnType<typeof setTimeout> | null = null;
let attempts = 0;
let hooksInstalled = false;
/** A 4001 was answered by a refresh and no socket was accepted since: the next one backs off. */
let refreshedOnClose = false;
/** Between `connect()` and `disconnect()`: a page that wakes up logged out stays quiet. */
let wanted = false;
/** Grows at each `disconnect()`: a refresh answered after it opens nothing. */
let session = 0;
/** The current socket was accepted. */
let accepted = false;
let acceptTimer: ReturnType<typeof setTimeout> | null = null;
let probeTimer: ReturnType<typeof setTimeout> | null = null;
let hiddenSince: number | null = null;
/** A frame arrived since the last ping. */
let heard = false;

function setStatus(status: LiveStatus): void {
  useLive.setState({ status });
}

/** `min(1000 × 2^n, 30000) + random(0..500)` ms, as Sowel's client. */
export function reconnectDelay(attempt: number): number {
  return Math.min(1000 * Math.pow(2, attempt), MAX_RECONNECT_DELAY) + Math.random() * 500;
}

function socketUrl(): string {
  const protocol = window.location.protocol === "https:" ? "wss:" : "ws:";
  return `${protocol}//${window.location.host}/ws`;
}

/** Recipe events come in bursts (a state change per tick): one read per 1 s window (spec 024, R3). */
const refetchInstances = coalesceCalls(() => {
  void useRecipes.getState().fetchInstances();
}, 1000);

type Read = () => Promise<unknown>;

/** Grows at each new round of reads and at each close: the older one stops. */
let reading = 0;
let readTimer: ReturnType<typeof setTimeout> | null = null;

function stopReading(): void {
  reading++;
  if (readTimer) clearTimeout(readTimer);
  readTimer = null;
}

/** Runs the reads `READS_AT_ONCE` at a time; those that got no answer are run again later. The
 *  count of unanswered reads is the client's: a read beside a refused one may be run twice. */
function readAll(reads: Read[], round: number): void {
  const mine = reading;
  const queue = [...reads];
  const again: Read[] = [];
  let running = 0;
  const next = (): void => {
    if (mine !== reading) return;
    const read = queue.shift();
    if (!read) {
      if (running === 0 && again.length > 0 && round < READ_AGAIN_MS.length) {
        readTimer = setTimeout(() => readAll(again, round + 1), READ_AGAIN_MS[round]);
      }
      return;
    }
    running++;
    const before = unansweredReads();
    void read().finally(() => {
      running--;
      if (unansweredReads() > before) again.push(read);
      next();
    });
  };
  for (let i = 0; i < READS_AT_ONCE; i++) next();
}

/** The stores read again: events may have been lost while the socket was closed (spec 013 closes slow clients). */
function refetchAll(): void {
  stopReading();
  const reads: Read[] = [
    () => useZones.getState().fetchZones(),
    () => useEquipments.getState().fetchEquipments(),
    () => useZoneAggregation.getState().fetchAggregation(),
    () => useDevices.getState().fetchDevices(),
    () => usePairing.getState().refresh(),
    () => useModes.getState().fetchModes(),
    () => useRecipes.getState().fetchRecipes(),
    () => useRecipes.getState().fetchInstances(),
    () => useDeviceDetail.getState().reload(),
    () => useHomeSettings.getState().fetch(),
    () => useTimezone.getState().fetch(),
    () => useSowel.getState().fetch(),
    () => useClock.getState().fetch(),
  ];
  // The mode only changes with a restart, which closes the socket: read it at each opening (spec 092).
  if (useAuth.getState().user?.role === "admin") {
    reads.push(() => useSupervisor.getState().fetch());
  }
  readAll(reads, 0);
}

function apply(event: LiveEvent): void {
  switch (event.type) {
    case "zone.created":
      useZones.getState().handleZoneCreated(event.zone);
      break;
    case "zone.updated":
      useZones.getState().handleZoneUpdated(event.zone);
      break;
    case "zone.removed":
      useZones.getState().handleZoneRemoved(event.zoneId);
      break;
    case "mode.created":
    case "mode.updated":
    case "mode.removed":
    case "mode.activated":
    case "mode.deactivated":
      useModes.getState().handleModeEvent();
      break;
    case "zone.data.changed":
      useZoneAggregation.getState().handleZoneDataChanged(event.zoneId, event.aggregatedData);
      break;
    case "equipment.created":
      useEquipments.getState().handleEquipmentCreated();
      break;
    case "equipment.updated":
      useEquipments.getState().handleEquipmentUpdated();
      break;
    case "equipment.removed":
      useEquipments.getState().handleEquipmentRemoved();
      break;
    case "equipment.data.changed":
      useEquipments
        .getState()
        .handleEquipmentDataChanged(event.equipmentId, event.alias, event.value);
      break;
    case "equipment.status.changed":
      useEquipments.getState().handleEquipmentStatusChanged(event.equipmentId, event.newStatus);
      break;
    case "device.discovered":
      useDevices.getState().addDevice(event.device);
      usePairing.getState().markNew(event.device.id);
      break;
    case "device.removed":
      useDevices.getState().removeDevice(event.deviceId);
      useDeviceDetail.getState().handleRemoved(event.deviceId);
      break;
    case "device.data.updated":
      useDeviceDetail.getState().handleDataUpdated(event);
      // As Sowel: a data update is the device heard (the Devices list's last seen, spec 114).
      useDevices.getState().updateDeviceHeartbeat(event.deviceId, event.timestamp);
      break;
    case "device.status_changed":
      useDevices.getState().updateDeviceStatus(event.deviceId, event.status);
      break;
    case "recipe.instance.created":
    case "recipe.instance.removed":
    case "recipe.instance.started":
    case "recipe.instance.stopped":
    case "recipe.instance.state.changed":
    case "recipe.instance.error":
      refetchInstances();
      break;
    case "system.sowel.changed":
      void useSowel.getState().fetch();
      break;
    case "system.update.available":
      useUpdateEvents.setState({
        available: event.latest,
        // The box sends it only for a release it can install.
        version: {
          current: event.current,
          latest: event.latest,
          updateAvailable: true,
          releaseUrl: event.releaseUrl === "" ? null : event.releaseUrl,
        },
      });
      break;
    case "system.update.progress":
      // Any progress opens the overlay: another browser's update shows here too.
      useUpdateEvents.setState({
        progress: event.message,
        error: null,
        failure: null,
        inProgress: true,
        operation: "update",
      });
      break;
    case "system.update.error":
      useUpdateEvents.getState().setFailure({ message: event.error, operation: event.operation });
      break;
  }
}

function isEvent(value: unknown): value is LiveEvent {
  return (
    typeof value === "object" &&
    value !== null &&
    typeof (value as { type?: unknown }).type === "string"
  );
}

/** An array of events or a single one; anything else is ignored. */
function onMessage(data: unknown, onConnected: () => void): void {
  try {
    const parsed: unknown = JSON.parse(String(data));
    for (const event of Array.isArray(parsed) ? parsed : [parsed]) {
      if (!isEvent(event)) continue;
      if ((event as { type: string }).type === "connected") onConnected();
      else apply(event);
    }
  } catch {
    // Ignore malformed messages.
  }
}

function clearSocketTimers(): void {
  if (acceptTimer) clearTimeout(acceptTimer);
  if (probeTimer) clearTimeout(probeTimer);
  acceptTimer = null;
  probeTimer = null;
}

function scheduleReconnect(): void {
  if (socket || timer) return;
  timer = setTimeout(() => {
    timer = null;
    attempts++;
    connect();
  }, reconnectDelay(attempts));
}

/** Asks the host for a pong; a socket silent afterwards is half open and is replaced. */
function probe(probed: WebSocket): void {
  if (probeTimer) clearTimeout(probeTimer);
  heard = false;
  probed.send(JSON.stringify({ type: "ping" }));
  probeTimer = setTimeout(() => {
    probeTimer = null;
    if (socket !== probed || heard) return;
    clearSocketTimers();
    stopReading();
    socket = null;
    probed.onclose = null;
    probed.onmessage = null;
    probed.close();
    setStatus("closed");
    connect();
  }, PROBE_TIMEOUT_MS);
}

/** The page comes back or the network does: a socket that is gone is opened at once, one that
 *  says it is open is probed (Sowel's #1353). */
function wake(): void {
  if (!wanted) return;
  if (!socket) {
    connect();
    return;
  }
  if (socket.readyState !== WebSocket.OPEN) return;
  if (accepted && hiddenSince !== null && Date.now() - hiddenSince >= RESYNC_AFTER_HIDDEN_MS) {
    refetchAll();
  }
  probe(socket);
}

function installWakeHooks(): void {
  if (hooksInstalled) return;
  hooksInstalled = true;
  document.addEventListener("visibilitychange", () => {
    if (document.visibilityState === "visible") {
      wake();
      hiddenSince = null;
    } else {
      hiddenSince ??= Date.now();
    }
  });
  window.addEventListener("online", wake);
  // Restored from the back/forward cache (iOS): no visibilitychange then.
  window.addEventListener("pageshow", wake);
}

/** Opens the socket (a no-op while one is open or opening). The stores fetch once it is accepted. */
export function connect(): void {
  installWakeHooks();
  wanted = true;
  if (socket) return;
  if (timer) {
    clearTimeout(timer);
    timer = null;
  }
  const current = new WebSocket(socketUrl(), subprotocols());
  socket = current;
  accepted = false;
  // Each attempt shows as "connecting" (the top bar's link indicator); a wait between two says "closed".
  setStatus("connecting");
  const accept = () => {
    if (accepted || socket !== current) return;
    accepted = true;
    if (acceptTimer) clearTimeout(acceptTimer);
    acceptTimer = null;
    attempts = 0;
    refreshedOnClose = false;
    useLive.setState({ status: "open", busy: false });
    refetchAll();
  };
  current.onopen = () => {
    current.send(JSON.stringify({ type: "subscribe", topics: TOPICS }));
    acceptTimer = setTimeout(accept, ACCEPTED_AFTER_MS);
  };
  current.onmessage = (message) => {
    heard = true;
    onMessage(message.data, accept);
  };
  current.onclose = (event) => {
    if (socket === current) socket = null;
    clearSocketTimers();
    stopReading();
    useLive.setState({
      status: "closed",
      busy:
        event?.code === CLOSE_TRY_AGAIN_LATER && event.reason !== REASON_NOT_LOADED && !accepted,
    });
    if (event?.code === CLOSE_UNAUTHORIZED && !refreshedOnClose) {
      // The token is expired or refused: a new one, then the socket again. A refused refresh
      // shows the login screen (the auth store), and the home closes this connection; a passing
      // failure is tried again after the usual wait.
      refreshedOnClose = true;
      const mine = session;
      void useAuth
        .getState()
        .refreshSession()
        .then((ok) => {
          if (mine !== session) return;
          if (ok) {
            if (!socket && !timer) connect();
          } else if (hasSession()) {
            refreshedOnClose = false;
            scheduleReconnect();
          }
        });
      return;
    }
    // A second 4001 waits; the one after it asks for new tokens again.
    if (event?.code === CLOSE_UNAUTHORIZED) refreshedOnClose = false;
    scheduleReconnect();
  };
  current.onerror = () => {
    // `onclose` follows.
  };
}

/** Closes the socket and cancels the reconnection (tests; the page itself never leaves). */
export function disconnect(): void {
  wanted = false;
  session++;
  if (timer) {
    clearTimeout(timer);
    timer = null;
  }
  clearSocketTimers();
  stopReading();
  useClock.getState().clear();
  hiddenSince = null;
  const current = socket;
  socket = null;
  attempts = 0;
  refreshedOnClose = false;
  if (current) {
    current.onclose = null;
    current.close();
  }
  useLive.setState({ status: "connecting", busy: false });
}
