// Issue 236: a relay that never reported shows a dash on every surface, never Off or Closed, and a
// press on it sends ON.
import { cleanup, fireEvent, render, screen } from "@testing-library/preact";
import { afterEach, describe, expect, it, vi } from "vitest";
import i18n from "../../i18n";
import { resetStores } from "../../test-utils";
import { EMPTY } from "../../lib/format";
import type { EquipmentWithDetails } from "../../types";
import { relayStateOn, relayValue } from "./bindingUtils";
import { LightControl } from "./LightControl";
import { CompactEquipmentCard } from "../home/CompactEquipmentCard";
import { EquipmentWidget } from "../dashboard/EquipmentWidget";
import { resolveWidgetPresentation } from "../dashboard/presentation/resolveWidgetPresentation";
import {
  equipmentWidget,
  light,
  plug,
  poolPump,
  waterHeater,
  waterValve,
} from "../dashboard/tile-fixtures";

afterEach(() => {
  cleanup();
  resetStores();
});

const t = i18n.getFixedT("en");

/** The equipment with its relay's reading replaced. */
function reading(equipment: EquipmentWithDetails, value: unknown): EquipmentWithDetails {
  return {
    ...equipment,
    dataBindings: equipment.dataBindings.map((b) =>
      b.category === "on_off_state" ? { ...b, value } : b,
    ),
  };
}

const CASES = [
  [true, true],
  [false, false],
  [null, null],
  ["unavailable", null],
] as const;

describe("relayValue", () => {
  it.each(CASES)("reads %s as %s", (value, state) => {
    expect(relayValue(value)).toBe(state);
    expect(relayStateOn(reading(light("l", "Lamp", "z", false), value).dataBindings)).toBe(
      state === true,
    );
  });
});

describe.each(CASES)("a relay at %s", (value, state) => {
  const word = state === null ? EMPTY : state ? "On" : "Off";

  it("says so on its control, and a press sends ON unless it is on", async () => {
    const execute = vi.fn(async () => {});
    render(
      <LightControl
        equipment={reading(light("l", "Lamp", "z", false), value)}
        onExecuteOrder={execute}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: word }));
    await vi.waitFor(() => expect(execute).toHaveBeenCalledWith("state", state ? "OFF" : "ON"));
  });

  it("says so on its dashboard tile", () => {
    render(
      <EquipmentWidget
        widget={equipmentWidget("w", "l")}
        equipment={reading(light("l", "Lamp", "z", false), value)}
        onExecuteOrder={async () => {}}
      />,
    );
    expect(screen.getByText(word)).toBeTruthy();
  });

  it("says so for a plug, a water heater, a pool pump and a water valve", () => {
    for (const equipment of [plug(), waterHeater(), poolPump()]) {
      const tile = resolveWidgetPresentation(
        equipmentWidget("w", equipment.id),
        reading(equipment, value),
        t,
      )!;
      expect(tile.state.primary).toBe(word);
    }
    const valve = resolveWidgetPresentation(
      equipmentWidget("w", "va"),
      reading(waterValve(), value),
      t,
    )!;
    expect(valve.state.primary).toBe(state === null ? EMPTY : state ? "Open" : "Closed");
  });

  it("shows a dash on its room row only while unknown", () => {
    render(
      <CompactEquipmentCard equipment={reading(plug(), value)} onExecuteOrder={async () => {}} />,
    );
    expect(screen.queryByText(EMPTY) !== null).toBe(state === null);
  });
});
