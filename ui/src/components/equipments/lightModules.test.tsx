// A light on two modules on every surface that reads or drives it (spec 122).
import { cleanup, fireEvent, render, screen } from "@testing-library/preact";
import type { TFunction } from "i18next";
import { afterEach, describe, expect, it, vi } from "vitest";
import { dataBinding, equipment, orderBinding, resetStores } from "../../test-utils";
import type { EquipmentWithDetails } from "../../types";
import { EquipmentWidget } from "../dashboard/EquipmentWidget";
import { getMobileClickAction } from "../dashboard/mobile-click-action";
import { equipmentWidget } from "../dashboard/tile-fixtures";
import { EquipmentDetailSheet } from "../dashboard/WidgetDetailSheet";
import { isRunning } from "./equipment-running";
import { LightControl } from "./LightControl";

afterEach(() => {
  cleanup();
  resetStores();
});

/** Off on the first module, on on the second. */
function twoModules(type: EquipmentWithDetails["type"] = "light_onoff"): EquipmentWithDetails {
  const module = (n: number, alias: string, on: boolean) => ({
    data: dataBinding(alias, "on_off_state", on, { deviceId: `d${n}`, key: "state" }),
    order: orderBinding("l", alias, "enum", {
      category: "toggle_power",
      deviceId: `d${n}`,
      key: "state",
    }),
  });
  const modules = [module(1, "state", false), module(2, "state_2", true)];
  return equipment("l", "Lamp", type, "z", {
    dataBindings: modules.map((m) => m.data),
    orderBindings: modules.map((m) => m.order),
  });
}

const BOTH_OFF = [
  ["state_2", "OFF"],
  ["state", "OFF"],
];

const executor = () => vi.fn<(alias: string, value: unknown) => Promise<void>>(async () => {});
const sheetExecutor = () =>
  vi.fn<(id: string, alias: string, value: unknown) => Promise<void>>(async () => {});

describe("a light on two modules, only the second on", () => {
  it("is shown on and driven whole from the page", async () => {
    const execute = executor();
    render(<LightControl equipment={twoModules()} onExecuteOrder={execute} />);
    fireEvent.click(screen.getByRole("button", { name: "On" }));
    await vi.waitFor(() => expect(execute.mock.calls).toEqual(BOTH_OFF));
  });

  it("is shown on and driven whole from the row", async () => {
    const execute = executor();
    render(<LightControl equipment={twoModules()} onExecuteOrder={execute} compact />);
    fireEvent.click(screen.getByTitle("Turn off"));
    await vi.waitFor(() => expect(execute.mock.calls).toEqual(BOTH_OFF));
    expect(isRunning(twoModules())).toBe(true);
  });

  it("is shown on and driven whole from the tile", async () => {
    const execute = sheetExecutor();
    render(
      <EquipmentWidget
        widget={equipmentWidget("w", "l")}
        equipment={twoModules()}
        onExecuteOrder={execute}
      />,
    );
    fireEvent.click(screen.getByTitle("Turn off"));
    await vi.waitFor(() => expect(execute.mock.calls.map((c) => c.slice(1))).toEqual(BOTH_OFF));
  });

  it("is shown on and driven whole from the dashboard's sheet", async () => {
    const execute = sheetExecutor();
    render(
      <EquipmentDetailSheet
        widget={equipmentWidget("w", "l")}
        equipment={twoModules("light_dimmable")}
        onExecuteOrder={execute}
        onClose={() => {}}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "On" }));
    await vi.waitFor(() => expect(execute.mock.calls.map((c) => c.slice(1))).toEqual(BOTH_OFF));
  });

  it("is driven whole by a tap on the phone", async () => {
    const execute = sheetExecutor();
    const action = getMobileClickAction(
      equipmentWidget("w", "l"),
      twoModules(),
      ((key: string) => key) as unknown as TFunction,
      execute,
      () => {},
    );
    expect(action?.kind).toBe("toggle");
    if (action?.kind === "toggle") action.run();
    await vi.waitFor(() => expect(execute.mock.calls.map((c) => c.slice(1))).toEqual(BOTH_OFF));
  });
});
