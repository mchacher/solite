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

/** The Mac's answer at its start: nothing measured yet, no day. */
const nulls = Array<null>(48).fill(null);
const HEALTH = {
  series: { internalKb: nulls, psramKb: nulls, lockMs: nulls, link: nulls },
  step: "PT30M",
  from: "2026-12-05T10:30:00.000Z",
  linkKind: null,
  limits: {
    internalKb: { warning: 80, error: 64 },
    psramKb: null,
    lockMs: { warning: 20, error: 100 },
    rssiDbm: { warning: -70, error: -80 },
    downMin: { warning: 1, error: 5 },
  },
  floors: { internalKb: 64, psramKb: 512, lockMs: 20, rssiDbm: -70 },
  days: [],
  verdict: { kind: "empty" },
};

describe("ResourcesPage (spec 073, R2)", () => {
  it("shows the one Resources card (spec 113), then the Health card", async () => {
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
      "GET /api/v1/system/health": { body: HEALTH },
    });
    render(<ResourcesPage />);
    expect(screen.getByRole("heading", { level: 1, name: "Resources" })).toBeTruthy();
    expect(await screen.findByRole("heading", { level: 2, name: "Resources" })).toBeTruthy();
    expect(await screen.findByRole("heading", { level: 2, name: "Health" })).toBeTruthy();
    expect(screen.queryByRole("heading", { level: 2, name: "Health over time" })).toBeNull();
    await screen.findByRole("heading", { level: 2, name: "Health" });
    const headings = screen.getAllByRole("heading", { level: 2 }).map((h) => h.textContent);
    expect(headings).toEqual(["Resources", "Health"]);
    expect(await screen.findByTestId("health-empty")).toBeTruthy();
    // The host reads no memory: the Recipes bar only.
    expect(await screen.findByText("Recipes")).toBeTruthy();
    expect(screen.queryByText("Memory")).toBeNull();
    expect(screen.queryByText("Fast memory")).toBeNull();
  });
});
