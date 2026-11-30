import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/preact";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { asStandardUser, mockApi, resetStores, type Route } from "../../test-utils";
import type { ModeWithDetails } from "../../types";
import { ModesPage, splitGroups } from "./ModesPage";

const mode = (name: string, extra: Partial<ModeWithDetails> = {}): ModeWithDetails => ({
  id: `id-${name}`,
  name,
  active: false,
  createdAt: "2026-11-28T10:00:00.000Z",
  updatedAt: "2026-11-28T10:00:00.000Z",
  impacts: [],
  ...extra,
});

const MODES = [
  mode("Day", { group: "Time", active: true }),
  mode("Night", { group: "Time" }),
  mode("Away"),
];

beforeEach(() => {
  vi.spyOn(window, "confirm").mockReturnValue(true);
});

afterEach(async () => {
  cleanup();
  resetStores();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
  await new Promise((resolve) => setTimeout(resolve, 50));
});

function setup(routes: Record<string, Route | Route[]> = {}, modes = MODES) {
  const api = mockApi({ "GET /api/v1/modes": { body: modes }, ...routes });
  render(<ModesPage />);
  return api;
}

describe("splitGroups", () => {
  it("puts the grouped modes under their group, by name, and the others apart", () => {
    const { groups, ungrouped } = splitGroups([
      mode("b", { group: "Z" }),
      mode("a", { group: "Z" }),
      mode("x", { group: "A" }),
      mode("lone"),
    ]);
    expect(groups.map((g) => [g.name, g.modes.map((m) => m.name)])).toEqual([
      ["A", ["x"]],
      ["Z", ["a", "b"]],
    ]);
    expect(ungrouped.map((m) => m.name)).toEqual(["lone"]);
  });
});

describe("ModesPage", () => {
  it("shows a group as one choice with the active mode checked, and the others as switches", async () => {
    setup();
    await screen.findByRole("radiogroup", { name: "Time" });
    expect(screen.getByRole("heading", { level: 1, name: "Modes" }).className).toContain("sr-only");
    expect(screen.getByRole("button", { name: "Add mode" }).className).toContain("bg-primary-fill");
    const group = screen.getByRole("radiogroup", { name: "Time" });
    expect(within(group).getByRole("radio", { name: "Day" }).getAttribute("aria-checked")).toBe(
      "true",
    );
    expect(within(group).getByRole("radio", { name: "Night" }).getAttribute("aria-checked")).toBe(
      "false",
    );
    expect(screen.getByRole("switch", { name: "Away" }).getAttribute("aria-checked")).toBe("false");
    expect(screen.getByText("3 modes")).toBeTruthy();
  });

  it("picks a mode with one tap and clears the group with a tap on the active one", async () => {
    const api = setup({
      "POST /api/v1/modes/id-Night/activate": { body: { ok: true } },
      "POST /api/v1/modes/id-Day/deactivate": { body: { ok: true } },
    });
    const group = await screen.findByRole("radiogroup", { name: "Time" });
    fireEvent.click(within(group).getByRole("radio", { name: "Night" }));
    await waitFor(() => expect(api.count("POST /api/v1/modes/id-Night/activate")).toBe(1));
    fireEvent.click(within(group).getByRole("radio", { name: "Day" }));
    await waitFor(() => expect(api.count("POST /api/v1/modes/id-Day/deactivate")).toBe(1));
  });

  it("turns an ungrouped mode on with its switch", async () => {
    const api = setup({ "POST /api/v1/modes/id-Away/activate": { body: { ok: true } } });
    fireEvent.click(await screen.findByRole("switch", { name: "Away" }));
    await waitFor(() => expect(api.count("POST /api/v1/modes/id-Away/activate")).toBe(1));
  });

  it("a standard user (spec 077): no Add mode, no pencil, the switches and the group choice still send", async () => {
    asStandardUser();
    const api = setup({
      "POST /api/v1/modes/id-Away/activate": { body: { ok: true } },
      "POST /api/v1/modes/id-Night/activate": { body: { ok: true } },
    });
    const group = await screen.findByRole("radiogroup", { name: "Time" });
    expect(screen.queryByRole("button", { name: "Add mode" })).toBeNull();
    expect(screen.queryByRole("button", { name: /Edit mode/ })).toBeNull();
    fireEvent.click(within(group).getByRole("radio", { name: "Night" }));
    await waitFor(() => expect(api.count("POST /api/v1/modes/id-Night/activate")).toBe(1));
    fireEvent.click(screen.getByRole("switch", { name: "Away" }));
    await waitFor(() => expect(api.count("POST /api/v1/modes/id-Away/activate")).toBe(1));
  });

  it("creates a mode with its group, offering the existing groups", async () => {
    const api = setup({ "POST /api/v1/modes": { status: 201, body: mode("Eve") } });
    await screen.findByRole("radiogroup", { name: "Time" });
    fireEvent.click(screen.getByRole("button", { name: "Add mode" }));
    const dialog = screen.getByRole("dialog");
    expect(dialog.querySelectorAll("datalist option")).toHaveLength(1);
    fireEvent.input(within(dialog).getByLabelText("Name"), { target: { value: " Eve " } });
    fireEvent.input(within(dialog).getByLabelText(/Group/), { target: { value: "Time" } });
    fireEvent.click(within(dialog).getByRole("button", { name: "Create" }));
    await waitFor(() => expect(api.count("POST /api/v1/modes")).toBe(1));
    expect(api.calls.find((c) => c.key === "POST /api/v1/modes")?.body).toEqual({
      name: "Eve",
      icon: null,
      description: null,
      group: "Time",
    });
  });

  it("edits a mode, leaving its group with an empty field, and deletes it", async () => {
    const api = setup({
      "PUT /api/v1/modes/id-Day": { body: mode("Day") },
      "DELETE /api/v1/modes/id-Night": { status: 204 },
    });
    await screen.findByRole("radiogroup", { name: "Time" });
    fireEvent.click(screen.getAllByRole("button", { name: "Edit mode" })[0]!);
    let dialog = screen.getByRole("dialog");
    fireEvent.input(within(dialog).getByLabelText(/Group/), { target: { value: "" } });
    fireEvent.click(within(dialog).getByRole("button", { name: "Save" }));
    await waitFor(() => expect(api.count("PUT /api/v1/modes/id-Day")).toBe(1));
    expect(api.calls.find((c) => c.key === "PUT /api/v1/modes/id-Day")?.body).toMatchObject({
      name: "Day",
      group: null,
    });
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());

    fireEvent.click(screen.getAllByRole("button", { name: "Edit mode" })[1]!);
    dialog = screen.getByRole("dialog");
    fireEvent.click(within(dialog).getByRole("button", { name: "Delete" }));
    expect(window.confirm).toHaveBeenCalledWith('Delete mode "Night"?');
    await waitFor(() => expect(api.count("DELETE /api/v1/modes/id-Night")).toBe(1));
  });

  it("says so when there is no mode, and when the list cannot be read", async () => {
    setup({}, []);
    await screen.findByText("No modes yet");
    cleanup();
    resetStores();
    mockApi({ "GET /api/v1/modes": { status: 500, body: { error: "boom" } } });
    await act(async () => {
      render(<ModesPage />);
    });
    await screen.findByText("Failed to load modes");
  });
});
