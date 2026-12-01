// The Add widget window (spec 075): two tabs, only the types the box serves, four families.
import { cleanup, fireEvent, render, screen } from "@testing-library/preact";
import { afterEach, describe, expect, it, vi } from "vitest";
import { equipment as equipmentOf, resetStores, zone } from "../../test-utils";
import { AddWidgetModal } from "./AddWidgetModal";
import { button, light, plug, sensor, shutter, thermostat } from "./tile-fixtures";

afterEach(() => {
  cleanup();
  resetStores();
});

const tree = [zone("root", "Home", [zone("z", "Kitchen", [], "root")])];
const equipments = [
  light("l", "Lamp", "z", false),
  shutter("sh", "Shutter", "z"),
  thermostat("th", "Heating", "z"),
  sensor("s", "Climate", "z"),
  plug("p", "Plug", "z"),
  button("b", "Remote", "z"),
  equipmentOf("w", "Boiler", "water_heater", "z"),
  equipmentOf("r", "Radiator", "heater", "z"),
  equipmentOf("v", "Garden valve", "water_valve", "z"),
  equipmentOf("m1", "Sub-meter", "energy_meter", "z"),
  equipmentOf("m2", "Main meter", "main_energy_meter", "z"),
  equipmentOf("m3", "Solar meter", "energy_production_meter", "z"),
  equipmentOf("ap", "Washer", "appliance", "z"),
  equipmentOf("f", "Ventilation", "vmc", "z"),
  equipmentOf("sc", "Screen", "display", "z"),
  equipmentOf("a", "Awning", "awning", "z"),
  equipmentOf("d", "Garage door", "door", "z"),
  equipmentOf("g", "Gate", "gate", "z"),
  equipmentOf("pp", "Pump", "pool_pump", "z"),
  equipmentOf("pc", "Cover", "pool_cover", "z"),
  equipmentOf("pa", "Heat pump", "pool_heat_pump", "z"),
];

function open(props: { onAddEquipment?: () => void; onAddZone?: () => void } = {}) {
  const onClose = vi.fn();
  render(
    <AddWidgetModal
      equipments={equipments}
      zones={tree}
      onAddEquipment={props.onAddEquipment ?? vi.fn()}
      onAddZone={props.onAddZone ?? vi.fn()}
      onClose={onClose}
    />,
  );
  return onClose;
}

describe("AddWidgetModal", () => {
  it("has two tabs, no Recipe tab", () => {
    open();
    expect(screen.getByRole("button", { name: "Equipment" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Zone" })).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Recipe" })).toBeNull();
  });

  it("lists only the served types of the chosen zone, and adds one", () => {
    const onAddEquipment = vi.fn();
    const onClose = open({ onAddEquipment });
    fireEvent.change(screen.getAllByRole("combobox")[0], { target: { value: "z" } });
    for (const name of [
      "Lamp",
      "Shutter",
      "Heating",
      "Climate",
      "Plug",
      "Remote",
      // Spec 084: the water heater, the heater and the water valve are served.
      "Boiler",
      "Radiator",
      "Garden valve",
      // Spec 091: the three energy meters and the appliance.
      "Sub-meter",
      "Main meter",
      "Solar meter",
      "Washer",
      // Spec 091 (blocks B and D): the awning, the door, the gate, the pool pump and the cover.
      "Awning",
      "Garage door",
      "Gate",
      "Pump",
      "Cover",
      // Spec 094: the ventilation.
      "Ventilation",
    ]) {
      expect(screen.getByText(name)).toBeTruthy();
    }
    expect(screen.queryByText("Heat pump")).toBeNull();
    expect(screen.queryByText("Screen")).toBeNull();
    fireEvent.click(screen.getByText("Lamp"));
    expect(onAddEquipment).toHaveBeenCalledWith("l");
    expect(onClose).toHaveBeenCalled();
  });

  it("the Zone tab offers four families, no awnings, and adds the pair", () => {
    const onAddZone = vi.fn();
    open({ onAddZone });
    fireEvent.click(screen.getByRole("button", { name: "Zone" }));
    for (const family of ["Lights", "Shutters", "Heating", "Sensors"]) {
      expect(screen.getByRole("button", { name: family })).toBeTruthy();
    }
    expect(screen.queryByRole("button", { name: "Awnings" })).toBeNull();
    const add = screen.getByRole("button", { name: "Add zone widget" }) as HTMLButtonElement;
    expect(add.disabled).toBe(true);
    fireEvent.change(screen.getAllByRole("combobox")[0], { target: { value: "z" } });
    fireEvent.click(screen.getByRole("button", { name: "Shutters" }));
    fireEvent.click(add);
    expect(onAddZone).toHaveBeenCalledWith("z", "shutters");
  });
});
