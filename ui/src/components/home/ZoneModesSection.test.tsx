import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/preact";
import { afterEach, describe, expect, it, vi } from "vitest";
import { light, mockApi, resetStores } from "../../test-utils";
import { useEquipments } from "../../store/useEquipments";
import { useModes } from "../../store/useModes";
import type { ModeWithDetails, ZoneModeImpact } from "../../types";
import { ZoneModesSection } from "./ZoneModesSection";

afterEach(() => {
  cleanup();
  resetStores();
  vi.unstubAllGlobals();
});

const garageLight = light("l1", "Garage light", "garage", true);

function impact(mode: string, actions: ZoneModeImpact["actions"]): ZoneModeImpact {
  return { id: `i-${mode}`, modeId: mode, zoneId: "garage", actions };
}

function mode(id: string, name: string, extra: Partial<ModeWithDetails> = {}): ModeWithDetails {
  return {
    id,
    name,
    active: false,
    createdAt: "2026-11-29T00:00:00.000Z",
    updatedAt: "2026-11-29T00:00:00.000Z",
    impacts: [],
    ...extra,
  };
}

const lightOff = { type: "order", equipmentId: "l1", orderAlias: "state", value: "OFF" } as const;

function renderSlice(modes: ModeWithDetails[]) {
  useEquipments.setState({ equipments: [garageLight] });
  useModes.setState({ modes, loaded: true });
  render(<ZoneModesSection zoneId="garage" />);
}

describe("ZoneModesSection", () => {
  it("shows the modes with an impact here, how many are active, and the active row in green", () => {
    renderSlice([
      mode("night", "Night", { active: true, impacts: [impact("night", [lightOff])] }),
      mode("day", "Day"),
    ]);
    expect(screen.getByText("Modes")).toBeTruthy();
    expect(screen.getByText("1 active")).toBeTruthy();
    expect(screen.getByText("Night")).toBeTruthy();
    expect(screen.queryByText("Day")).toBeNull();
    expect(screen.getByText("1 action")).toBeTruthy();
    expect(screen.getByText(/globally active/)).toBeTruthy();
    const row = screen.getByText("Night").closest("div.grid");
    expect(row?.className).toContain("border-l-success");
  });

  it("the plus lists the modes with no impact here, and picking one opens its editor", () => {
    renderSlice([
      mode("night", "Night", { impacts: [impact("night", [lightOff])] }),
      mode("day", "Day"),
    ]);
    fireEvent.click(screen.getByRole("button", { name: "Add mode" }));
    expect(screen.getByRole("button", { name: "Day" })).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Night" })).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Day" }));
    expect(screen.getByText("Impacts")).toBeTruthy();
    expect(screen.getByText("Add action")).toBeTruthy();
  });

  it("adding an order action of a room's equipment sends the impact with that action", async () => {
    const saved = [mode("day", "Day", { impacts: [impact("day", [lightOff])] })];
    const api = mockApi({
      "PUT /api/v1/modes/day/impacts/garage": { body: saved[0]!.impacts[0] },
      "GET /api/v1/modes": { body: saved },
    });
    renderSlice([mode("day", "Day")]);
    fireEvent.click(screen.getByRole("button", { name: "Add mode" }));
    fireEvent.click(screen.getByRole("button", { name: "Day" }));
    fireEvent.click(screen.getByText("Add action"));
    fireEvent.change(screen.getByRole("combobox"), { target: { value: "l1" } });
    fireEvent.click(screen.getByRole("button", { name: "Off" }));
    fireEvent.click(screen.getByRole("button", { name: "+ Add" }));
    await waitFor(() => expect(useModes.getState().modes[0]?.impacts).toHaveLength(1));
    expect(api.calls[0]).toEqual({
      key: "PUT /api/v1/modes/day/impacts/garage",
      body: { actions: [lightOff] },
    });
  });

  it("removing the last action sends DELETE for the impact", async () => {
    const api = mockApi({
      "DELETE /api/v1/modes/night/impacts/garage": { status: 204 },
      "GET /api/v1/modes": { body: [mode("night", "Night")] },
    });
    renderSlice([mode("night", "Night", { impacts: [impact("night", [lightOff])] })]);
    fireEvent.click(screen.getByTitle("Configure"));
    const trash = document.querySelector("svg.lucide-trash-2")?.closest("button");
    expect(trash).toBeTruthy();
    fireEvent.click(trash!);
    await waitFor(() => expect(api.count("DELETE /api/v1/modes/night/impacts/garage")).toBe(1));
    expect(api.count("PUT /api/v1/modes/night/impacts/garage")).toBe(0);
  });

  it("the Delete button of the editor sends DELETE too", async () => {
    const api = mockApi({
      "DELETE /api/v1/modes/night/impacts/garage": { status: 204 },
      "GET /api/v1/modes": { body: [mode("night", "Night")] },
    });
    renderSlice([mode("night", "Night", { impacts: [impact("night", [lightOff])] })]);
    fireEvent.click(screen.getByTitle("Configure"));
    fireEvent.click(screen.getByRole("button", { name: "Delete" }));
    await waitFor(() => expect(api.count("DELETE /api/v1/modes/night/impacts/garage")).toBe(1));
  });

  it("a refusal of the box shows in the editor and nothing changes", async () => {
    mockApi({
      "PUT /api/v1/modes/night/impacts/garage": {
        status: 409,
        body: { error: "Mode impacts are full" },
      },
    });
    renderSlice([mode("night", "Night", { impacts: [impact("night", [lightOff])] })]);
    fireEvent.click(screen.getByTitle("Configure"));
    fireEvent.click(screen.getByText("Add action"));
    fireEvent.change(screen.getByRole("combobox"), { target: { value: "l1" } });
    fireEvent.click(screen.getByRole("button", { name: "On" }));
    fireEvent.click(screen.getByRole("button", { name: "+ Add" }));
    const alert = await screen.findByRole("alert");
    expect(alert.textContent).toBe("Mode impacts are full");
    expect(useModes.getState().modes[0]?.impacts[0]?.actions).toHaveLength(1);
  });
});
