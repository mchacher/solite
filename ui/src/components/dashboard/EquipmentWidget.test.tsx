// The equipment tiles (spec 075, Sowel's EquipmentWidget cut to the box's types): what each shows
// and the order it sends.
import { cleanup, fireEvent, render, screen, within } from "@testing-library/preact";
import { afterEach, describe, expect, it, vi } from "vitest";
import { dataBinding, equipment as equipmentOf, resetStores } from "../../test-utils";
import { EquipmentWidget } from "./EquipmentWidget";
import {
  button,
  dimmable,
  equipmentWidget,
  heater,
  light,
  plug,
  sensor,
  shutter,
  thermostat,
  waterHeater,
  waterValve,
} from "./tile-fixtures";
import type { EquipmentWithDetails, DashboardWidget } from "../../types";

afterEach(() => {
  cleanup();
  resetStores();
  vi.useRealTimers();
});

const flat = (text: string | null) => (text ?? "").replace(/[\u202f\u00a0]/g, " ");
const rangeOf = (container: Element) =>
  container.querySelector("input[type='range']") as HTMLInputElement;

function show(
  equipment: EquipmentWithDetails,
  widget: DashboardWidget = equipmentWidget("w", equipment.id),
  execute = vi.fn(async () => {}),
) {
  const view = render(
    <EquipmentWidget widget={widget} equipment={equipment} onExecuteOrder={execute} />,
  );
  return { execute, ...view };
}

describe("a light tile", () => {
  it("toggles on a click of the tile", async () => {
    const { execute } = show(light("l", "Lamp", "z", false));
    fireEvent.click(screen.getByText("Lamp").closest(".card")!);
    await vi.waitFor(() => expect(execute).toHaveBeenCalledWith("l", "state", "ON"));
    expect(execute).toHaveBeenCalledTimes(1);
  });

  it("toggles on its button, once (the click does not reach the tile as well)", async () => {
    const { execute } = show(light("l", "Lamp", "z", false));
    fireEvent.click(screen.getByTitle("Turn on"));
    await vi.waitFor(() => expect(execute).toHaveBeenCalledWith("l", "state", "ON"));
    expect(execute).toHaveBeenCalledTimes(1);
  });

  it("sends OFF for a light that is on, and does not toggle in edit mode", async () => {
    const execute = vi.fn(async () => {});
    render(
      <EquipmentWidget
        widget={equipmentWidget("w", "l")}
        equipment={light("l", "Lamp", "z", true)}
        onExecuteOrder={execute}
        editMode
      />,
    );
    fireEvent.click(screen.getByText("Lamp").closest(".card")!);
    expect(execute).not.toHaveBeenCalled();
    fireEvent.click(screen.getByTitle("Turn off"));
    await vi.waitFor(() => expect(execute).toHaveBeenCalledWith("l", "state", "OFF"));
  });

  it("a dimmable's slider sends the brightness on release only", async () => {
    const { execute, container } = show(dimmable());
    expect(flat(container.textContent)).toContain("50");
    const range = rangeOf(container);
    fireEvent.input(range, { target: { value: "200" } });
    expect(execute).not.toHaveBeenCalled();
    fireEvent.mouseUp(range);
    await vi.waitFor(() => expect(execute).toHaveBeenCalledWith("m", "brightness", 200));
  });

  it("a disabled light has no button and no tile action", () => {
    const { execute } = show(light("l", "Lamp", "z", false, { enabled: false }));
    expect(screen.queryByTitle("Turn on")).toBeNull();
    fireEvent.click(screen.getByText("Lamp").closest(".card")!);
    expect(execute).not.toHaveBeenCalled();
  });
});

describe("a shutter tile", () => {
  it("shows its position and sends open, stop and close", async () => {
    const { execute, container } = show(shutter());
    expect(flat(container.textContent)).toContain("40");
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
  });

  it("has no Stop when the shutter cannot stop", () => {
    show(shutter("sh", "Shutter", "z", 40, ["OPEN", "CLOSE"]));
    expect(screen.getByTitle("Open")).toBeTruthy();
    expect(screen.queryByTitle("Stop")).toBeNull();
  });
});

describe("a thermostat tile", () => {
  it("shows the temperature and the stepper sends the setpoint once", async () => {
    vi.useFakeTimers();
    const { execute } = show(thermostat());
    expect(flat(document.body.textContent)).toContain("20.5");
    fireEvent.click(screen.getByLabelText("Raise the setpoint"));
    await vi.advanceTimersByTimeAsync(5000);
    expect(execute).toHaveBeenCalledTimes(1);
    expect(execute).toHaveBeenCalledWith("th", "setpoint", 21.5);
  });
});

describe("a sensor tile", () => {
  it("shows every value, then only the chosen ones, in the chosen order", () => {
    const eq = sensor("s", "Climate", "z");
    const { unmount } = show(eq);
    let text = flat(document.body.textContent);
    expect(text).toContain("12.6");
    expect(text).toContain("59");
    unmount();
    show(eq, equipmentWidget("w", "s", { config: { visibleBindings: ["humidity"] } }));
    text = flat(document.body.textContent);
    expect(text).toContain("59");
    expect(text).not.toContain("12.6");
  });
});

describe("a button tile (Sowel's isSensor: sensor, button or weather)", () => {
  it("is the sensor tile: its last action, no control", () => {
    const { container } = show(button());
    expect(container.textContent).toContain("single");
    expect(within(container as HTMLElement).queryByRole("button")).toBeNull();
    // The sensor tile's drawing, not the generic tile's raw value.
    expect(container.querySelector("svg")).not.toBeNull();
    expect(container.querySelector(".tabular-nums.text-body.text-text-secondary")).toBeNull();
  });
});

describe("the empty value, an en dash as Sowel's", () => {
  it("a shutter with no position shows an en dash beside its drawing", () => {
    const eq = shutter("sh", "Shutter", "z", 40);
    eq.dataBindings[0].value = null;
    const { container } = show(eq);
    expect(container.textContent).toContain("\u2013");
  });

  it("a thermostat with no temperature shows an en dash", () => {
    const eq = thermostat("th", "Heating", "z");
    eq.dataBindings[0].value = null;
    const { container } = show(eq);
    expect(container.textContent).toContain("\u2013");
  });
});

describe("a switch tile (Sowel's switch presentation)", () => {
  it("shows its state and toggles through the state order", async () => {
    const { execute } = show(plug("p", "Plug", "z", false));
    expect(screen.getByText("Off")).toBeTruthy();
    fireEvent.click(screen.getByTitle("Turn on"));
    await vi.waitFor(() => expect(execute).toHaveBeenCalledWith("p", "state", "ON"));
  });

  it("reads On when the plug is on, and sends OFF", async () => {
    const { execute } = show(plug("p", "Plug", "z", true));
    expect(screen.getByText("On")).toBeTruthy();
    fireEvent.click(screen.getByTitle("Turn off"));
    await vi.waitFor(() => expect(execute).toHaveBeenCalledWith("p", "state", "OFF"));
  });
});

describe("the pinned tiles of spec 084", () => {
  it("a water heater shows On, its water temperature and power, and sends OFF", async () => {
    const { execute, container } = show(
      waterHeater("w", "Boiler", "z", true, { waterTemperature: 56, power: 1500 }),
    );
    expect(screen.getByText("On")).toBeTruthy();
    expect(flat(container.textContent)).toContain("56");
    expect(flat(container.textContent)).toContain("1.5 kW");
    fireEvent.click(screen.getByTitle("Turn off"));
    await vi.waitFor(() => expect(execute).toHaveBeenCalledWith("w", "state", "OFF"));
  });

  it("a water valve shows Open or Closed and sends the order of its toggle", async () => {
    const closed = show(waterValve("v", "Garden valve", "z", false));
    expect(screen.getByText("Closed")).toBeTruthy();
    fireEvent.click(screen.getByTitle("Turn on"));
    await vi.waitFor(() => expect(closed.execute).toHaveBeenCalledWith("v", "state", "ON"));
    cleanup();
    show(waterValve("v", "Garden valve", "z", true));
    expect(screen.getByText("Open")).toBeTruthy();
  });

  it("a heater shows its mode; a tap in eco sends comfort (OFF), from unknown sends comfort too", async () => {
    const eco = show(heater("h", "Radiator", "z", true));
    expect(screen.getByText("Eco")).toBeTruthy();
    fireEvent.click(screen.getByTitle("Turn on"));
    await vi.waitFor(() => expect(eco.execute).toHaveBeenCalledWith("h", "state", "OFF"));
    cleanup();
    const unknown = show(heater("h", "Radiator", "z", null));
    expect(screen.getByText("Unknown")).toBeTruthy();
    fireEvent.click(screen.getByTitle("Turn on"));
    await vi.waitFor(() => expect(unknown.execute).toHaveBeenCalledWith("h", "state", "OFF"));
  });
});

describe("the generic tile", () => {
  it("an equipment whose type is not served gets the generic tile", () => {
    const vmc = equipmentOf("h", "Ventilation", "vmc", "z", {
      dataBindings: [dataBinding("power", "power", 1500, { equipmentId: "h", unit: "W" })],
    });
    const { container } = show(vmc);
    expect(screen.getByText("Ventilation")).toBeTruthy();
    expect(flat(container.textContent)).toContain("1.5 kW");
    expect(within(container as HTMLElement).queryByRole("button")).toBeNull();
  });

  it("says so when there is no data", () => {
    show(equipmentOf("x", "Empty", "vmc", "z"));
    expect(screen.getByText("No data")).toBeTruthy();
  });
});

describe("an offline equipment", () => {
  it("keeps its tile and its last values, as Sowel's tile (no distinct offline look)", () => {
    const { container } = show(sensor("s", "Climate", "z", { status: "offline" }));
    expect(screen.getByText("Climate")).toBeTruthy();
    expect(flat(container.textContent)).toContain("12.6");
  });
});

describe("the tile's title", () => {
  it("links to the equipment's page, and a manual label replaces the name and the zone line", () => {
    const eq = light("l", "Lamp", "z", false);
    render(
      <EquipmentWidget
        widget={equipmentWidget("w", "l", { label: "Reading lamp" })}
        equipment={eq}
        equipmentZone="Kitchen"
        onExecuteOrder={vi.fn()}
      />,
    );
    const link = screen.getByText("Reading lamp").closest("a")!;
    // `?from=dashboard`: the equipment page's Back returns here (Sowel's equipmentLinkState).
    expect(link.getAttribute("href")).toBe("#/equipments/l?from=dashboard");
    expect(screen.queryByText("Kitchen")).toBeNull();
    cleanup();
    render(
      <EquipmentWidget
        widget={equipmentWidget("w", "l")}
        equipment={eq}
        equipmentZone="Kitchen"
        onExecuteOrder={vi.fn()}
      />,
    );
    expect(screen.getByText("Kitchen")).toBeTruthy();
  });
});
