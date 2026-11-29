import { cleanup, render, screen } from "@testing-library/preact";
import { afterEach, describe, expect, it, vi } from "vitest";
import { mockApi, resetStores } from "../../test-utils";
import { ResourcesPage } from "./ResourcesPage";

afterEach(() => {
  cleanup();
  resetStores();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

const SUPERVISOR = {
  mode: "normal",
  bootCause: "power-on",
  lastIncident: null,
  restartsLastHour: 0,
  restartsLastDay: 0,
};

describe("ResourcesPage (spec 073, R2)", () => {
  it("shows the Resources card and the Health card", async () => {
    mockApi({
      "GET /api/v1/system/resources": {
        body: {
          runtime: { held: 620_000, limit: 1_000_000, recipes: 0 },
          scripts: [],
          catalogue: { readAt: "2026-11-27T10:00:00.000Z", error: null },
        },
      },
      "GET /api/v1/plugins": { body: [] },
      "GET /api/v1/system/supervisor": { body: SUPERVISOR },
    });
    render(<ResourcesPage />);
    expect(screen.getByRole("heading", { level: 1, name: "Resources" })).toBeTruthy();
    expect(await screen.findByRole("heading", { level: 2, name: "Resources" })).toBeTruthy();
    expect(await screen.findByRole("heading", { level: 2, name: "Health" })).toBeTruthy();
    // The host reads no memory: the Recipes bar only.
    expect(await screen.findByText("Recipes")).toBeTruthy();
    expect(screen.queryByText("Memory")).toBeNull();
    expect(screen.queryByText("Fast memory")).toBeNull();
  });
});
