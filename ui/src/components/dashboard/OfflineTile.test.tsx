// The offline tile (Sowel's #1578): one tile for every type, on a computer and on a phone.
import { cleanup, fireEvent, render, screen } from "@testing-library/preact";
import { afterEach, describe, expect, it, vi } from "vitest";
import { dataBinding, equipment, orderBinding, resetStores } from "../../test-utils";
import type { EquipmentType } from "../../types";
import { equipmentWidget } from "./tile-fixtures";
import { WidgetRenderer } from "./WidgetRenderer";

afterEach(() => {
  cleanup();
  resetStores();
});

const TYPES: EquipmentType[] = [
  "light_onoff",
  "light_dimmable",
  "shutter",
  "thermostat",
  "gate",
  "switch",
  "vmc",
  "water_heater",
  "energy_meter",
  "appliance",
  "sensor",
];

function show(type: EquipmentType, status: "offline" | "online", isMobile: boolean) {
  const item = equipment("e", "Thing", type, "z", {
    status,
    dataBindings: [
      dataBinding("state", "on_off_state", true),
      dataBinding("temperature", "temperature", 21.5),
      dataBinding("gate_state", "opening_state", "closed"),
    ],
    orderBindings: [
      orderBinding("e", "state", "enum", { category: "toggle_power" }),
      orderBinding("e", "command", "boolean", { category: "gate_trigger" }),
    ],
  });
  const send = vi.fn().mockResolvedValue(undefined);
  const open = vi.fn();
  const { container } = render(
    <WidgetRenderer
      widget={equipmentWidget("w", "e")}
      equipmentMap={new Map([["e", item]])}
      zoneMap={new Map()}
      zoneLabels={new Map()}
      equipmentZones={new Map()}
      equipments={[item]}
      onExecuteOrder={send}
      isMobile={isMobile}
      onOpenDetail={open}
    />,
  );
  return { tile: container.querySelector(".card") as HTMLElement, send };
}

describe.each([
  ["computer", false],
  ["phone", true],
])("offline tile, %s", (_surface, mobile) => {
  it.each(TYPES)("%s: the badge, no last value, no control, no order", (type) => {
    const { tile, send } = show(type, "offline", mobile);
    expect(screen.getByText("Disconnected")).toBeTruthy();
    expect(tile.textContent?.replace(/, .*/, "")).toBe("ThingDisconnected");
    expect(tile.querySelector("button, input")).toBeNull();
    fireEvent.click(tile);
    expect(send).not.toHaveBeenCalled();
  });

  it("online: the ordinary tile", () => {
    show("light_onoff", "online", mobile);
    expect(screen.queryByText("Disconnected")).toBeNull();
  });
});

it("a sensor keeps its low battery sign, which may be the reason", () => {
  const item = equipment("e", "Thing", "sensor", "z", {
    status: "offline",
    dataBindings: [dataBinding("battery", "battery", 9)],
  });
  const { container } = render(
    <WidgetRenderer
      widget={equipmentWidget("w", "e")}
      equipmentMap={new Map([["e", item]])}
      zoneMap={new Map()}
      zoneLabels={new Map()}
      equipmentZones={new Map()}
      equipments={[item]}
      onExecuteOrder={vi.fn()}
    />,
  );
  expect(container.textContent?.replace(/\s/g, "")).toContain("9%");
});
