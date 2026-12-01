// The equipment row (spec 069, Sowel's CompactEquipmentCard cut to the box's types): the controls
// of each type, the stretched link, the offline, degraded and disabled rows, the refused orders.
import { act, cleanup, fireEvent, render, screen } from "@testing-library/preact";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { ApiError } from "../../api/client";
import {
  FakeWebSocket,
  openSocket,
  storeSession,
  homeRoutes,
  installFakeWebSocket,
  light,
  mockApi,
  resetStores,
  zone,
  advance,
} from "../../test-utils";
import { App } from "../../App";
import { useEquipments } from "../../store/useEquipments";
import { CompactEquipmentCard } from "./CompactEquipmentCard";
import {
  appliance,
  awning,
  door,
  energyMeter,
  gate,
  heater,
  poolCover,
  poolPump,
  vmc,
  waterHeater,
  waterValve,
} from "../dashboard/tile-fixtures";
import { dataBinding, equipment as equipmentOf, sensor } from "../../test-utils";
import type { EquipmentWithDetails, OrderBindingWithDetails } from "../../types";

afterEach(() => {
  cleanup();
  resetStores();
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

describe("light control (Sowel's LightControl, compact)", () => {
  beforeEach(() => {
    installFakeWebSocket();
    window.location.hash = "#/zone/garage"; // an empty address is the dashboard (spec 075)
  });

  it("sends ON with the button disabled while it waits, and shows the new state only when the device confirms it", async () => {
    let answer: () => void = () => {};
    const pending = new Promise<void>((resolve) => (answer = resolve));
    const api = mockApi({
      ...homeRoutes({
        zones: [zone("root", "Home", [zone("garage", "Garage", [], "root")])],
        equipments: [light("l", "Garage light", "garage", false)],
      }),
      "POST /api/v1/equipments/l/orders/state": async () => {
        await pending;
        return { status: 204 };
      },
    });
    storeSession();
    render(<App />);
    await openSocket();
    const button = await screen.findByTitle("Turn on");
    fireEvent.click(button);
    await vi.waitFor(() => expect(api.count("POST /api/v1/equipments/l/orders/state")).toBe(1));
    expect(api.calls.find((c) => c.key === "POST /api/v1/equipments/l/orders/state")!.body).toEqual(
      { value: "ON" },
    );
    expect((screen.getByTitle("Turn on") as HTMLButtonElement).disabled).toBe(true);
    // The answer is in, the state is not: no optimistic value.
    await act(async () => answer());
    await vi.waitFor(() =>
      expect((screen.getByTitle("Turn on") as HTMLButtonElement).disabled).toBe(false),
    );
    expect(screen.queryByTitle("Turn off")).toBeNull();
    // The device's confirmation, through the socket, turns it on.
    act(() =>
      FakeWebSocket.last.receive([
        { type: "equipment.data.changed", equipmentId: "l", alias: "state", value: true },
      ]),
    );
    expect(await screen.findByTitle("Turn off")).toBeTruthy();
    expect(useEquipments.getState().equipments[0].dataBindings[0].value).toBe(true);
  });

  it("sends OFF for a light that is on", async () => {
    const execute = vi.fn(async () => {});
    render(
      <CompactEquipmentCard equipment={light("l", "Light", "z", true)} onExecuteOrder={execute} />,
    );
    fireEvent.click(screen.getByTitle("Turn off"));
    await vi.waitFor(() => expect(execute).toHaveBeenCalledWith("l", "state", "OFF"));
  });
});

describe("a refused order", () => {
  async function pressWith(error: Error) {
    vi.useFakeTimers();
    const execute = vi.fn(async () => {
      throw error;
    });
    render(
      <CompactEquipmentCard equipment={light("l", "Light", "z", false)} onExecuteOrder={execute} />,
    );
    fireEvent.click(screen.getByTitle("Turn on"));
    await advance(0);
  }

  it("shows the text of a 502 under the equipment, then removes it after 5 s", async () => {
    await pressWith(new ApiError(502, "No answer from the device"));
    expect(screen.getByRole("alert").textContent).toBe("No answer from the device");
    await advance(4999);
    expect(screen.getByRole("alert")).toBeTruthy();
    await advance(1);
    expect(screen.queryByRole("alert")).toBeNull();
  });

  it("shows the text of a 503", async () => {
    await pressWith(new ApiError(503, "Busy"));
    expect(screen.getByRole("alert").textContent).toBe("Busy");
  });

  it("shows the translated text of a network error, not the browser's", async () => {
    await pressWith(new ApiError(0, "Failed to fetch"));
    expect(screen.getByRole("alert").textContent).toBe("Cannot reach Solite");
  });
});

describe("the name opens the equipment's page (spec 030, R2)", () => {
  beforeEach(() => {
    window.location.hash = "";
  });

  it("links a light's name to its page, the power button still sends its order", async () => {
    const onExecuteOrder = vi.fn(async () => {});
    render(
      <CompactEquipmentCard
        equipment={light("l", "Garage light", "garage", false)}
        onExecuteOrder={onExecuteOrder}
      />,
    );
    const link = screen.getByText("Garage light").closest("a")!;
    expect(link.getAttribute("href")).toBe("#/equipments/l");
    fireEvent.click(link);
    expect(window.location.hash).toBe("#/equipments/l");
    expect(onExecuteOrder).not.toHaveBeenCalled();
    fireEvent.click(screen.getByTitle("Turn on"));
    await vi.waitFor(() => expect(onExecuteOrder).toHaveBeenCalledWith("l", "state", "ON"));
  });

  it("links a sensor's and any other equipment's name to its page", () => {
    render(
      <>
        <CompactEquipmentCard
          equipment={sensor("s", "Climate", "garage")}
          onExecuteOrder={vi.fn()}
        />
        <CompactEquipmentCard
          equipment={equipmentOf("d", "Front door", "door", "garage")}
          onExecuteOrder={vi.fn()}
        />
      </>,
    );
    expect(screen.getByText("Climate").closest("a")!.getAttribute("href")).toBe("#/equipments/s");
    expect(screen.getByText("Front door").closest("a")!.getAttribute("href")).toBe(
      "#/equipments/d",
    );
  });
});

// ---- Spec 069: the controls of each type ----------------------------------------------------

function orderOf(
  id: string,
  alias: string,
  category: OrderBindingWithDetails["category"],
  type: OrderBindingWithDetails["type"],
  extra: Partial<OrderBindingWithDetails> = {},
): OrderBindingWithDetails {
  return {
    id: `ob-${id}-${alias}`,
    equipmentId: id,
    deviceOrderId: `do-${alias}`,
    alias,
    deviceId: "d",
    deviceName: "Device",
    key: alias,
    type,
    category,
    ...extra,
  };
}

function dimmable(on = true, extra: Partial<EquipmentWithDetails> = {}): EquipmentWithDetails {
  const base = light("m", "Dimmer", "z", on);
  return equipmentOf("m", "Dimmer", "light_dimmable", "z", {
    dataBindings: [
      ...base.dataBindings,
      dataBinding("brightness", "light_brightness", 127, { equipmentId: "m" }),
    ],
    orderBindings: [
      ...base.orderBindings,
      orderOf("m", "brightness", "set_brightness", "number", { min: 0, max: 254 }),
    ],
    ...extra,
  });
}

function shutter(
  move: Partial<OrderBindingWithDetails> = {},
  extra: Partial<EquipmentWithDetails> = {},
): EquipmentWithDetails {
  return equipmentOf("sh", "Garage door", "shutter", "z", {
    dataBindings: [dataBinding("position", "shutter_position", 40, { equipmentId: "sh" })],
    orderBindings: [
      orderOf("sh", "state", "shutter_move", "enum", {
        enumValues: ["OPEN", "CLOSE", "STOP"],
        ...move,
      }),
      orderOf("sh", "position", "set_shutter_position", "number"),
    ],
    ...extra,
  });
}

function thermostat(
  withSetpoint = true,
  extra: Partial<EquipmentWithDetails> = {},
): EquipmentWithDetails {
  return equipmentOf("th", "Heating", "thermostat", "z", {
    ...extra,
    dataBindings: [
      dataBinding("temperature", "temperature", 20.5, { equipmentId: "th", unit: "°C" }),
      dataBinding("setpoint", "setpoint", 21, { equipmentId: "th", unit: "°C" }),
    ],
    orderBindings: withSetpoint
      ? [orderOf("th", "setpoint", "set_setpoint", "number", { min: 16, max: 30 })]
      : [],
  });
}

const flat = (text: string | null) => (text ?? "").replace(/[\u202f\u00a0]/g, " ");
const rangeOf = (container: Element) =>
  container.querySelector("input[type='range']") as HTMLInputElement;

describe("lights", () => {
  it("light_onoff: the power button toggles the state order", async () => {
    const execute = vi.fn(async () => {});
    render(
      <CompactEquipmentCard equipment={light("l", "Lamp", "z", false)} onExecuteOrder={execute} />,
    );
    fireEvent.click(screen.getByTitle("Turn on"));
    await vi.waitFor(() => expect(execute).toHaveBeenCalledWith("l", "state", "ON"));
  });

  it("light_dimmable: the brightness control sends its order on release", async () => {
    const execute = vi.fn(async () => {});
    const { container } = render(
      <CompactEquipmentCard equipment={dimmable()} onExecuteOrder={execute} />,
    );
    const range = rangeOf(container);
    expect(range).toBeTruthy();
    fireEvent.input(range, { target: { value: "200" } });
    expect(execute).not.toHaveBeenCalled(); // nothing leaves while dragging
    fireEvent.mouseUp(range);
    await vi.waitFor(() => expect(execute).toHaveBeenCalledTimes(1));
    expect(execute).toHaveBeenCalledWith("m", "brightness", 200);
  });

  it("light_color: the power button and the brightness control, as Sowel's LightControl", async () => {
    const execute = vi.fn(async () => {});
    const base = dimmable();
    const colour = equipmentOf("c", "Colour", "light_color", "z", {
      dataBindings: base.dataBindings,
      orderBindings: base.orderBindings,
    });
    const { container } = render(
      <CompactEquipmentCard equipment={colour} onExecuteOrder={execute} />,
    );
    fireEvent.click(screen.getByTitle("Turn off"));
    await vi.waitFor(() => expect(execute).toHaveBeenCalledWith("c", "state", "OFF"));
    expect(rangeOf(container)).toBeTruthy();
  });

  it("a light with no state order has no control, its state is the reading", () => {
    const readOnly = light("l", "Read only", "z", true, { orderBindings: [] });
    const { container } = render(
      <CompactEquipmentCard equipment={readOnly} onExecuteOrder={vi.fn()} />,
    );
    expect(screen.queryByRole("button")).toBeNull();
    expect(container.querySelector("[data-row-part=controls]")).toBeNull();
    expect(screen.getByText("On")).toBeTruthy();
  });
});

describe("a switch", () => {
  const plug = (power: boolean) => {
    const base = light("p", "Plug", "z", true);
    return equipmentOf("p", "Plug", "switch", "z", {
      dataBindings: [
        ...base.dataBindings,
        ...(power
          ? [
              dataBinding("power", "power", 42, {
                equipmentId: "p",
                unit: "W",
                lastUpdated: new Date().toISOString(),
              }),
            ]
          : []),
      ],
      orderBindings: base.orderBindings,
    });
  };

  it("with a power binding: the on/off control and its live power in W", () => {
    render(<CompactEquipmentCard equipment={plug(true)} onExecuteOrder={vi.fn()} />);
    expect(screen.getByTitle("Turn off")).toBeTruthy();
    expect(flat(document.body.textContent)).toContain("42 W");
  });

  it("with no power binding: the on/off control only", () => {
    render(<CompactEquipmentCard equipment={plug(false)} onExecuteOrder={vi.fn()} />);
    expect(screen.getByTitle("Turn off")).toBeTruthy();
    expect(flat(document.body.textContent)).not.toMatch(/\d W/);
  });
});

describe("a sensor", () => {
  it("shows its first value and the battery alert, the other values as extra readings", () => {
    const eq = sensor("s", "Climate", "z");
    eq.dataBindings.push(dataBinding("battery", "battery", 12, { equipmentId: "s", unit: "%" }));
    const { container } = render(<CompactEquipmentCard equipment={eq} onExecuteOrder={vi.fn()} />);
    const items = [...container.querySelectorAll("[data-row-readings] > div")] as HTMLElement[];
    expect(items).toHaveLength(2);
    expect(flat(items[0].textContent)).toContain("12.6");
    expect(flat(items[0].textContent)).toContain("12%"); // the low battery
    expect(flat(items[1].textContent)).toContain("59");
  });

  it("a disabled sensor keeps its values, has no control and is not dimmed", () => {
    const eq = sensor("s", "Climate", "z", { enabled: false });
    const { container } = render(<CompactEquipmentCard equipment={eq} onExecuteOrder={vi.fn()} />);
    expect(flat(container.textContent)).toContain("59");
    expect(screen.queryByRole("button")).toBeNull();
    expect(container.querySelector(".opacity-50")).toBeNull();
  });
});

describe("a shutter", () => {
  it("opens, stops and closes through the move order, and the slider sends the position on release", async () => {
    const execute = vi.fn(async () => {});
    const { container } = render(
      <CompactEquipmentCard equipment={shutter()} onExecuteOrder={execute} />,
    );
    // One order at a time: each button waits for the box's answer.
    for (const [title, calls] of [
      ["Open", 1],
      ["Stop", 2],
      ["Close", 3],
    ] as const) {
      fireEvent.click(screen.getByTitle(title));
      await vi.waitFor(() => expect(execute).toHaveBeenCalledTimes(calls));
      await vi.waitFor(() =>
        expect((screen.getByTitle(title) as HTMLButtonElement).disabled).toBe(false),
      );
    }
    expect(execute.mock.calls).toEqual([
      ["sh", "state", "OPEN"],
      ["sh", "state", "STOP"],
      ["sh", "state", "CLOSE"],
    ]);
    const range = rangeOf(container);
    fireEvent.input(range, { target: { value: "70" } });
    expect(execute).toHaveBeenCalledTimes(3);
    fireEvent.mouseUp(range);
    await vi.waitFor(() => expect(execute).toHaveBeenCalledTimes(4));
    expect(execute).toHaveBeenLastCalledWith("sh", "position", 70);
  });

  it("draws its position in the tile, named for screen readers", () => {
    render(<CompactEquipmentCard equipment={shutter()} onExecuteOrder={vi.fn()} />);
    const tile = screen.getByRole("img");
    expect(tile.getAttribute("aria-label")).toBe("Open 40%");
    expect(tile.querySelector("svg")).toBeTruthy();
  });

  it("a shutter that cannot stop has no stop button", () => {
    render(
      <CompactEquipmentCard
        equipment={shutter({ enumValues: ["OPEN", "CLOSE"] })}
        onExecuteOrder={vi.fn()}
      />,
    );
    expect(screen.getByTitle("Open")).toBeTruthy();
    expect(screen.queryByTitle("Stop")).toBeNull();
  });
});

describe("a thermostat", () => {
  it("shows the inside temperature, the stepper sends set_setpoint, and there is no power button", async () => {
    const execute = vi.fn(async () => {});
    render(<CompactEquipmentCard equipment={thermostat()} onExecuteOrder={execute} />);
    expect(flat(document.body.textContent)).toContain("20.5");
    expect(screen.queryByTitle("Turn on")).toBeNull();
    expect(screen.queryByTitle("Turn off")).toBeNull();
    vi.useFakeTimers();
    fireEvent.click(screen.getByLabelText("Raise the setpoint"));
    await advance(5000);
    expect(execute).toHaveBeenCalledTimes(1);
    expect(execute).toHaveBeenCalledWith("th", "setpoint", 21.5);
  });

  it("three clicks in a burst make one order", async () => {
    vi.useFakeTimers();
    const execute = vi.fn(async () => {});
    render(<CompactEquipmentCard equipment={thermostat()} onExecuteOrder={execute} />);
    const up = screen.getByLabelText("Raise the setpoint");
    fireEvent.click(up);
    fireEvent.click(up);
    fireEvent.click(up);
    await advance(5000);
    expect(execute).toHaveBeenCalledTimes(1);
    expect(execute).toHaveBeenCalledWith("th", "setpoint", 22.5);
  });

  it("with no setpoint binding: the temperature only", () => {
    render(<CompactEquipmentCard equipment={thermostat(false)} onExecuteOrder={vi.fn()} />);
    expect(flat(document.body.textContent)).toContain("20.5");
    expect(screen.queryByRole("button")).toBeNull();
  });
});

describe("the generic row", () => {
  it("a button shows its first binding's value, with no control", () => {
    const eq = equipmentOf("b", "Remote", "button", "z", {
      dataBindings: [dataBinding("action", "action", "single", { equipmentId: "b" })],
    });
    render(<CompactEquipmentCard equipment={eq} onExecuteOrder={vi.fn()} />);
    expect(screen.getByText("single")).toBeTruthy();
    expect(screen.queryByRole("button")).toBeNull();
  });

  it("an equipment with no binding shows its name and no reading", () => {
    const eq = equipmentOf("b", "Empty", "button", "z");
    const { container } = render(<CompactEquipmentCard equipment={eq} onExecuteOrder={vi.fn()} />);
    expect(screen.getByText("Empty")).toBeTruthy();
    expect(container.querySelector("[data-row-part=readings]")).toBeNull();
  });
});

describe("the row's states", () => {
  it("a click on the row opens the equipment's page, a control's click does not navigate", async () => {
    window.location.hash = "";
    const execute = vi.fn(async () => {});
    render(
      <CompactEquipmentCard equipment={light("l", "Lamp", "z", false)} onExecuteOrder={execute} />,
    );
    const link = screen.getByText("Lamp").closest("a")!;
    // The link is stretched over the whole row; the controls sit above it.
    expect(link.className).toContain("after:absolute");
    expect(link.className).toContain("after:inset-0");
    expect(document.querySelector("[data-row-part=controls]")!.className).toContain("relative");
    fireEvent.click(screen.getByTitle("Turn on"));
    await vi.waitFor(() => expect(execute).toHaveBeenCalled());
    expect(window.location.hash).toBe("");
    fireEvent.click(link);
    expect(window.location.hash).toBe("#/equipments/l");
  });

  it("every device offline: the minimal row, no control", () => {
    const eq = light("l", "Lamp", "z", true, { status: "offline" });
    const { container } = render(<CompactEquipmentCard equipment={eq} onExecuteOrder={vi.fn()} />);
    expect(screen.queryByRole("button")).toBeNull();
    expect(container.querySelector("[data-row-part]")).toBeNull();
    expect(screen.getByRole("status").textContent).toBe("Disconnected");
    expect(container.querySelector(".opacity-55")).toBeTruthy();
  });

  it("degraded: the badge is icon only, inline after the name", () => {
    const eq = light("l", "Lamp", "z", true, { status: "degraded" });
    render(<CompactEquipmentCard equipment={eq} onExecuteOrder={vi.fn()} />);
    const badge = screen.getByRole("status");
    expect(badge.textContent).toBe("");
    expect(badge.getAttribute("aria-label")).toContain("Degraded");
    expect(screen.getByTitle("Turn off")).toBeTruthy();
  });

  it("disabled: no control, not dimmed", () => {
    const eq = light("l", "Lamp", "z", true, { enabled: false });
    const { container } = render(<CompactEquipmentCard equipment={eq} onExecuteOrder={vi.fn()} />);
    expect(screen.queryByRole("button")).toBeNull();
    expect(container.querySelector(".opacity-50")).toBeNull();
  });

  it("disabled: icon and name only, no reading, no state pill (light, shutter, thermostat)", () => {
    const off = { enabled: false };
    for (const eq of [
      light("l", "Lamp", "z", true, off),
      shutter({}, off),
      thermostat(true, off),
    ]) {
      const { container, unmount } = render(
        <CompactEquipmentCard equipment={eq} onExecuteOrder={vi.fn()} />,
      );
      expect(container.querySelector("[data-row-part=readings]")).toBeNull();
      expect(container.querySelector("[data-row-part=controls]")).toBeNull();
      unmount();
    }
  });

  it("disabled switch: its power reading is gone too", () => {
    const eq = equipmentOf("sw", "Plug", "switch", "z", {
      enabled: false,
      dataBindings: [dataBinding("power", "power", 42, { equipmentId: "sw", unit: "W" })],
    });
    const { container } = render(<CompactEquipmentCard equipment={eq} onExecuteOrder={vi.fn()} />);
    expect(container.querySelector("[data-row-part=readings]")).toBeNull();
    expect(flat(container.textContent)).not.toContain("42");
  });

  it("on a narrow screen the readings give way first, the controls never", () => {
    const { container } = render(
      <CompactEquipmentCard equipment={shutter()} onExecuteOrder={vi.fn()} />,
    );
    const readings = container.querySelector("[data-row-part=readings]") as HTMLElement;
    const controls = container.querySelector("[data-row-part=controls]") as HTMLElement;
    expect(readings.className).toContain("overflow-clip");
    expect(readings.className).toContain(
      "group-has-[[data-row-part=controls]_button]/eqrow:min-w-0",
    );
    expect(controls.className).toContain("flex-shrink-0");
    expect(controls.className).not.toMatch(/(^|\s)hidden(\s|$)/);
  });
});

describe("a refused order, from any control", () => {
  it("a refused brightness release shows the box's text", async () => {
    const execute = vi.fn(async () => {
      throw new ApiError(502, "No answer from the device");
    });
    const { container } = render(
      <CompactEquipmentCard equipment={dimmable()} onExecuteOrder={execute} />,
    );
    const range = rangeOf(container);
    fireEvent.input(range, { target: { value: "10" } });
    fireEvent.mouseUp(range);
    expect((await screen.findByRole("alert")).textContent).toBe("No answer from the device");
  });

  it("a refused shutter button shows the box's text", async () => {
    const execute = vi.fn(async () => {
      throw new ApiError(503, "Busy");
    });
    render(<CompactEquipmentCard equipment={shutter()} onExecuteOrder={execute} />);
    fireEvent.click(screen.getByTitle("Close"));
    expect((await screen.findByRole("alert")).textContent).toBe("Busy");
  });

  it("a refused stepper order shows the box's text", async () => {
    vi.useFakeTimers();
    const execute = vi.fn(async () => {
      throw new ApiError(502, "Not applied by the thermostat");
    });
    render(<CompactEquipmentCard equipment={thermostat()} onExecuteOrder={execute} />);
    fireEvent.click(screen.getByLabelText("Raise the setpoint"));
    await advance(5000);
    expect(screen.getByRole("alert").textContent).toBe("Not applied by the thermostat");
    // The stepper puts the device's setpoint back (21), not the 21.5 asked.
    expect(flat(document.body.textContent)).toContain("21");
    expect(flat(document.body.textContent)).not.toContain("21.5");
  });
});

describe("the water heater, heater and water valve rows (spec 084)", () => {
  it("a water heater: a toggle sending OFF, the power and the water temperature", async () => {
    const execute = vi.fn(async () => {});
    const { container } = render(
      <CompactEquipmentCard
        equipment={waterHeater("w", "Boiler", "z", true, { waterTemperature: 56, power: 1500 })}
        onExecuteOrder={execute}
      />,
    );
    expect(container.textContent).toContain("56");
    expect(container.textContent).toMatch(/1[.,]5\s*kW/);
    fireEvent.click(screen.getByTitle("Turn off"));
    await vi.waitFor(() => expect(execute).toHaveBeenCalledWith("w", "state", "OFF"));
  });

  it("a water heater without power or temperature shows the toggle alone, with no day energy", () => {
    const { container } = render(
      <CompactEquipmentCard
        equipment={waterHeater("w", "Boiler", "z", false)}
        onExecuteOrder={vi.fn()}
      />,
    );
    expect(screen.getByTitle("Turn on")).toBeTruthy();
    expect(container.textContent).not.toMatch(/Wh/);
  });

  it("a water valve: a plain toggle, sending ON when closed", async () => {
    const execute = vi.fn(async () => {});
    render(
      <CompactEquipmentCard
        equipment={waterValve("v", "Garden valve", "z", false)}
        onExecuteOrder={execute}
      />,
    );
    fireEvent.click(screen.getByTitle("Turn on"));
    await vi.waitFor(() => expect(execute).toHaveBeenCalledWith("v", "state", "ON"));
  });

  it("a heater: the eco / comfort pill and a toggle; ON is eco, comfort is sent as OFF", async () => {
    const execute = vi.fn(async () => {});
    render(
      <CompactEquipmentCard
        equipment={heater("h", "Radiator", "z", true)}
        onExecuteOrder={execute}
      />,
    );
    expect(screen.getByText("Eco")).toBeTruthy();
    fireEvent.click(screen.getByTitle("Switch to comfort"));
    await vi.waitFor(() => expect(execute).toHaveBeenCalledWith("h", "state", "OFF"));
  });

  it("a heater with no reading reads Unknown", () => {
    render(
      <CompactEquipmentCard
        equipment={heater("h", "Radiator", "z", null)}
        onExecuteOrder={vi.fn()}
      />,
    );
    expect(screen.getByText("Unknown")).toBeTruthy();
  });

  it("a disabled one shows its name only, no control", () => {
    for (const eq of [
      waterHeater("w", "Boiler", "z", true),
      waterValve("v", "Garden valve", "z", true),
      heater("h", "Radiator", "z", true),
    ]) {
      const { unmount } = render(
        <CompactEquipmentCard equipment={{ ...eq, enabled: false }} onExecuteOrder={vi.fn()} />,
      );
      expect(screen.getByText(eq.name)).toBeTruthy();
      expect(screen.queryByRole("button")).toBeNull();
      unmount();
    }
  });
});

describe("the energy meter and appliance rows (spec 091)", () => {
  it("a meter's row shows its power and never an energy, with no control", () => {
    const { container } = render(
      <CompactEquipmentCard
        equipment={energyMeter("m", "Meter", "z", 1257, { energy: 12000 })}
        onExecuteOrder={vi.fn()}
      />,
    );
    expect(container.textContent).toMatch(/1[.,]3\s*kW/);
    expect(container.textContent).not.toMatch(/Wh/);
    expect(screen.queryByRole("button")).toBeNull();
  });

  it("a meter with no power shows a dash; the production meter's figure is green", () => {
    const none = render(
      <CompactEquipmentCard
        equipment={energyMeter("m", "Meter", "z", null)}
        onExecuteOrder={vi.fn()}
      />,
    );
    expect(none.container.textContent).toContain("–");
    cleanup();
    render(
      <CompactEquipmentCard
        equipment={energyMeter("p", "Solar", "z", 500, { type: "energy_production_meter" })}
        onExecuteOrder={vi.fn()}
      />,
    );
    expect(screen.getByText(/500\s*W/).className).toContain("text-success");
  });

  it("an appliance's row says Off, or its state word and its power", () => {
    render(
      <CompactEquipmentCard
        equipment={appliance("a", "Washer", "z", { power: 0 })}
        onExecuteOrder={vi.fn()}
      />,
    );
    expect(screen.getByText("Off")).toBeTruthy();
    cleanup();
    render(
      <CompactEquipmentCard
        equipment={appliance("a", "Washer", "z", { power: 800, state: "running" })}
        onExecuteOrder={vi.fn()}
      />,
    );
    expect(screen.getByText("Running")).toBeTruthy();
    expect(screen.getByText(/800\s*W/)).toBeTruthy();
  });
});

describe("the ventilation's row (spec 094)", () => {
  it("has the speed selector, sends one speed order, and none when disabled", async () => {
    const execute = vi.fn(async () => {});
    render(
      <CompactEquipmentCard
        equipment={vmc("vm", "Ventilation", "z", false, true)}
        onExecuteOrder={execute}
      />,
    );
    expect(screen.getByRole("button", { name: "V2" }).getAttribute("aria-pressed")).toBe("true");
    fireEvent.click(screen.getByRole("button", { name: "Off" }));
    await vi.waitFor(() => expect(execute).toHaveBeenCalledWith("vm", "speed", "off"));
    cleanup();
    render(
      <CompactEquipmentCard
        equipment={vmc("vm", "Ventilation", "z", false, false, { enabled: false })}
        onExecuteOrder={vi.fn()}
      />,
    );
    expect(screen.queryByRole("button", { name: "V1" })).toBeNull();
  });
});

describe("the rows of the awning, door, gate, pool pump and pool cover (spec 091)", () => {
  it("an awning's row has the awning's words and sends OPEN to retract", async () => {
    const execute = vi.fn(async () => {});
    render(
      <CompactEquipmentCard
        equipment={awning("aw", "Awning", "z", 100)}
        onExecuteOrder={execute}
      />,
    );
    expect(screen.getByText("Deployed")).toBeTruthy();
    fireEvent.click(screen.getByTitle("Retract"));
    await vi.waitFor(() => expect(execute).toHaveBeenCalledWith("aw", "state", "OPEN"));
    expect(screen.getByTitle("Extend")).toBeTruthy();
  });

  it("a door's row shows the pill of its word and the shutter's buttons", () => {
    render(
      <CompactEquipmentCard
        equipment={door("do", "Garage door", "z", { word: "FAULT" })}
        onExecuteOrder={vi.fn()}
      />,
    );
    expect(screen.getByText("Fault")).toBeTruthy();
    expect(screen.getByTitle("Open")).toBeTruthy();
    expect(screen.getByTitle("Close")).toBeTruthy();
  });

  it("a gate's row has its state pill and one button that sends the command with no value", async () => {
    const execute = vi.fn(async () => {});
    render(
      <CompactEquipmentCard
        equipment={gate("ga", "Gate", "z", "closed")}
        onExecuteOrder={execute}
      />,
    );
    expect(screen.getByText("Closed")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Open" }));
    await vi.waitFor(() => expect(execute).toHaveBeenCalledWith("ga", "command", null));
  });

  it("a gate with an enum command or disabled has no button", () => {
    render(
      <CompactEquipmentCard
        equipment={gate("ga", "Gate", "z", "open", { orderType: "enum" })}
        onExecuteOrder={vi.fn()}
      />,
    );
    expect(screen.queryByRole("button")).toBeNull();
    cleanup();
    render(
      <CompactEquipmentCard
        equipment={gate("ga", "Gate", "z", "open", { enabled: false })}
        onExecuteOrder={vi.fn()}
      />,
    );
    expect(screen.queryByRole("button")).toBeNull();
  });

  it("a pool pump's row has the light's toggle", async () => {
    const execute = vi.fn(async () => {});
    render(
      <CompactEquipmentCard
        equipment={poolPump("pp", "Pump", "z", false)}
        onExecuteOrder={execute}
      />,
    );
    fireEvent.click(screen.getByTitle("Turn on"));
    await vi.waitFor(() => expect(execute).toHaveBeenCalledWith("pp", "state", "ON"));
  });

  it("a pool cover's row has its position pill and the three buttons", async () => {
    const execute = vi.fn(async () => {});
    render(
      <CompactEquipmentCard
        equipment={poolCover("pc", "Cover", "z", 0)}
        onExecuteOrder={execute}
      />,
    );
    expect(screen.getByText("Closed")).toBeTruthy();
    fireEvent.click(screen.getByTitle("Stop"));
    await vi.waitFor(() => expect(execute).toHaveBeenCalledWith("pc", "state", "STOP"));
    expect(screen.getByTitle("Open")).toBeTruthy();
    expect(screen.getByTitle("Close")).toBeTruthy();
  });
});
