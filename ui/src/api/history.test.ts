import { afterEach, describe, expect, it, vi } from "vitest";
import { mockApi } from "../test-utils";
import { getHistory, getHistoryData } from "./history";

afterEach(() => vi.unstubAllGlobals());

describe("history api (spec 116)", () => {
  it("getHistory reads the aliases of an equipment", async () => {
    mockApi({ "GET /api/v1/history/s": { body: { aliases: ["temperature"] } } });
    expect(await getHistory("s")).toEqual({ aliases: ["temperature"] });
  });

  it("getHistoryData sends from, to and the aggregation (auto by default)", async () => {
    const api = mockApi({
      "GET /api/v1/history/s/temperature?from=-365d&aggregation=auto": {
        body: { points: [], resolution: "1d" },
      },
      "GET /api/v1/history/s/power?from=-6h&to=2026-12-13T00%3A00%3A00Z&aggregation=raw": {
        body: { points: [], resolution: "raw" },
      },
    });
    expect((await getHistoryData("s", "temperature", { from: "-365d" })).resolution).toBe("1d");
    await getHistoryData("s", "power", {
      from: "-6h",
      to: "2026-12-13T00:00:00Z",
      aggregation: "raw",
    });
    expect(api.calls).toHaveLength(2);
  });
});
