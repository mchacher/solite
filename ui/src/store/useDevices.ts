// Ported from Sowel ui/src/store/useDevices.ts (Sowel commit 5da84dc1, UI 1.87.0). Cuts: the device
// data (the devices page shows none, spec 017) and `updateDeviceName`'s siblings. Sowel's
// `updateDeviceHeartbeat` is back (spec 114): a data update moves the device's last seen.
// Added: `deleteDevice`. A device has no room of its own: nothing here writes `zoneId` (spec 019).
import { create } from "zustand";
import type { Device, DeviceStatus } from "../types";
import { getDevices, updateDevice, deleteDevice as apiDeleteDevice } from "../api";
import { apiErrorText } from "../lib/api-error";
import { liveRead } from "../lib/live-read";

interface DevicesState {
  /** All devices indexed by id, in pairing order (the API's order, then the discoveries). */
  devices: Record<string, Device>;
  loading: boolean;
  error: string | null;

  fetchDevices: () => Promise<void>;
  addDevice: (device: Device) => void;
  removeDevice: (deviceId: string) => void;
  updateDeviceStatus: (deviceId: string, status: DeviceStatus) => void;
  updateDeviceHeartbeat: (deviceId: string, timestamp: string) => void;
  updateDeviceName: (deviceId: string, name: string) => Promise<void>;
  deleteDevice: (deviceId: string) => Promise<void>;
}

type Devices = Record<string, Device>;

const reading = liveRead<Devices>();

/** A change told live: applied now, and again to the answer of a read on its way. */
function apply(key: string, patch: (devices: Devices) => Devices): void {
  reading.record(key, patch);
  useDevices.setState((state) => ({ devices: patch(state.devices) }));
}

/** A change of one device the list holds. */
function update(key: string, id: string, change: Partial<Device>): void {
  apply(`${key}:${id}`, (devices) =>
    devices[id] ? { ...devices, [id]: { ...devices[id], ...change } } : devices,
  );
}

export const useDevices = create<DevicesState>((set, get) => ({
  devices: {},
  loading: false,
  error: null,

  fetchDevices: async () => {
    set({ loading: true, error: null });
    await reading.run(
      async () => {
        const devices: Devices = {};
        for (const d of await getDevices()) {
          // eslint-disable-next-line @typescript-eslint/no-unused-vars
          const { data: _data, ...device } = d;
          devices[device.id] = device;
        }
        return devices;
      },
      (devices) => set({ devices, loading: false }),
      (err) => set({ loading: false, error: apiErrorText(err) }),
    );
  },

  addDevice: (device) => {
    apply(`device:${device.id}`, (devices) => ({ ...devices, [device.id]: device }));
  },

  removeDevice: (deviceId) => {
    apply(`device:${deviceId}`, (devices) => {
      // eslint-disable-next-line @typescript-eslint/no-unused-vars
      const { [deviceId]: _removed, ...rest } = devices;
      return rest;
    });
  },

  updateDeviceStatus: (deviceId, status) => {
    const now = new Date().toISOString();
    // A device that goes offline was not heard: its last seen stays.
    const seen = status === "offline" ? {} : { lastSeen: now };
    update("status", deviceId, { status, ...seen, updatedAt: now });
  },

  updateDeviceHeartbeat: (deviceId, timestamp) => {
    update("seen", deviceId, { lastSeen: timestamp });
  },

  updateDeviceName: async (deviceId, name) => {
    await change(set, get, deviceId, { name });
  },

  deleteDevice: async (deviceId) => {
    await apiDeleteDevice(deviceId);
    get().removeDevice(deviceId);
  },
}));

/** Optimistic update; on failure the old device is back and the caller gets the original error (#1124). */
async function change(
  set: (partial: Partial<DevicesState> | ((s: DevicesState) => Partial<DevicesState>)) => void,
  get: () => DevicesState,
  deviceId: string,
  patch: { name: string },
): Promise<void> {
  const device = get().devices[deviceId];
  if (!device) return;
  set((s) => ({ devices: { ...s.devices, [deviceId]: { ...device, ...patch } } }));
  try {
    await updateDevice(deviceId, patch);
  } catch (err) {
    set((s) => ({ devices: { ...s.devices, [deviceId]: device } }));
    throw err;
  }
}
