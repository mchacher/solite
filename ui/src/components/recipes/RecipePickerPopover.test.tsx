import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/preact";
import { afterEach, describe, expect, it, vi } from "vitest";
import { light, motionLightRecipe, resetStores, zone } from "../../test-utils";
import { useEquipments } from "../../store/useEquipments";
import { useZones } from "../../store/useZones";
import type { RecipeInfo } from "../../types";
import { RecipePickerPopover } from "./RecipePickerPopover";

afterEach(() => {
  cleanup();
  resetStores();
  vi.unstubAllGlobals();
});

const clock: RecipeInfo = {
  id: "clock",
  name: "Clock",
  description: "Does something at a time.",
  slots: [{ id: "zone", name: "Zone", description: "The zone", type: "zone", required: true }],
};
const heating: RecipeInfo = {
  id: "heating",
  name: "Heating",
  description: "Drives a thermostat.",
  slots: [
    { id: "zone", name: "Zone", description: "The zone", type: "zone", required: true },
    {
      id: "thermostat",
      name: "Thermostat",
      description: "The thermostat",
      type: "equipment",
      required: true,
      constraints: { equipmentType: "thermostat" },
    },
  ],
};
const recipes = [motionLightRecipe(), clock, heating];

function renderPicker(zoneId: string, onPick: (id: string) => void = vi.fn()) {
  useZones.setState({ tree: [zone("garage", "Garage"), zone("hall", "Hall")] });
  useEquipments.setState({ equipments: [light("l1", "Garage light", "garage", false)] });
  render(
    <RecipePickerPopover recipes={recipes} zoneId={zoneId} onPick={onPick} onClose={vi.fn()} />,
  );
}

describe("RecipePickerPopover", () => {
  it("a room with a light only: the recipes it can serve and the ones with no equipment slot", () => {
    const onPick = vi.fn();
    renderPicker("garage", onPick);
    expect(screen.getByText("Motion Light")).toBeTruthy();
    expect(screen.getByText("Clock")).toBeTruthy();
    expect(screen.queryByText("Heating")).toBeNull();
    fireEvent.click(screen.getByText("Clock"));
    expect(onPick).toHaveBeenCalledWith("clock");
  });

  it("a room with no equipment: only the recipes with no equipment slot", () => {
    renderPicker("hall");
    expect(screen.getByText("Clock")).toBeTruthy();
    expect(screen.queryByText("Motion Light")).toBeNull();
    expect(screen.queryByText("Heating")).toBeNull();
  });

  it("on a phone the list is a bottom sheet", async () => {
    vi.stubGlobal("matchMedia", (query: string) => ({
      matches: query.includes("max-width"),
      addEventListener: () => {},
      removeEventListener: () => {},
    }));
    renderPicker("garage");
    const sheet = document.querySelector(".animate-slide-up") as HTMLElement;
    expect(sheet).toBeTruthy();
    expect(sheet.textContent).toContain("Motion Light");
    expect(sheet.textContent).toContain("Add a recipe");
    // The sheet locks the page's scroll in an effect: wait for it, so it does not run after the test
    // environment is gone ("document is not defined", an unhandled error that fails the whole run).
    await waitFor(() => expect(document.body.style.overflow).toBe("hidden"));
  });
});
