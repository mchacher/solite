import { cleanup, fireEvent, render, screen } from "@testing-library/preact";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { resetStores } from "../../test-utils";
import { HistoryChart } from "./HistoryChart";

beforeEach(resetStores);
afterEach(cleanup);

const T0 = Date.parse("2026-12-13T08:00:00.000Z");
const at = (minutes: number) => new Date(T0 + minutes * 60_000).toISOString();
const draw = (props: Parameters<typeof HistoryChart>[0]) => render(<HistoryChart {...props} />);
/** The number of runs (`M`) in the drawn line. */
const runs = () => (screen.getByTestId("history-line").getAttribute("d")!.match(/M/g) ?? []).length;

describe("HistoryChart (spec 116, R4)", () => {
  it("draws at its measured width, so the ticks keep their size on a wide screen", async () => {
    // A ResizeObserver that reports a 900-pixel-wide box at once.
    class WideObserver {
      callback: ResizeObserverCallback;
      constructor(callback: ResizeObserverCallback) {
        this.callback = callback;
      }
      observe() {
        this.callback(
          [{ contentRect: { width: 900 } } as ResizeObserverEntry],
          this as unknown as ResizeObserver,
        );
      }
      disconnect() {}
      unobserve() {}
    }
    vi.stubGlobal("ResizeObserver", WideObserver);
    try {
      draw({
        resolution: "1h",
        unit: "°C",
        label: "Temperature",
        points: [
          { time: at(0), value: 20 },
          { time: at(60), value: 21 },
        ],
      });
      const svg = await screen.findByRole("img", { name: "Temperature" });
      await vi.waitFor(() => expect(svg.getAttribute("viewBox")).toBe("0 0 900 180"));
      expect(svg.getAttribute("height")).toBe("180");
    } finally {
      vi.unstubAllGlobals();
    }
  });

  it("draws a band and a line when the points carry min and max", () => {
    draw({
      resolution: "1h",
      unit: "°C",
      label: "Temperature",
      points: [
        { time: at(0), value: 20, min: 19, max: 21 },
        { time: at(60), value: 21, min: 20, max: 22 },
        { time: at(120), value: 20, min: 19, max: 21 },
      ],
    });
    expect(screen.getByTestId("history-band")).toBeTruthy();
    expect(screen.getByTestId("history-line").getAttribute("d")).toMatch(/^M/);
  });

  it("draws no band for points without min and max", () => {
    draw({
      resolution: "raw",
      label: "Temperature",
      points: [
        { time: at(0), value: 20 },
        { time: at(5), value: 21 },
      ],
    });
    expect(screen.queryByTestId("history-band")).toBeNull();
  });

  it("joins raw points 20 minutes apart and breaks at a 2-hour hole", () => {
    draw({
      resolution: "raw",
      label: "Temperature",
      points: [
        { time: at(0), value: 20 },
        { time: at(20), value: 21 },
        { time: at(40), value: 20 },
        { time: at(160), value: 22 },
        { time: at(180), value: 23 },
      ],
    });
    expect(runs()).toBe(2);
    cleanup();
    draw({
      resolution: "raw",
      label: "Temperature",
      points: [
        { time: at(0), value: 20 },
        { time: at(20), value: 21 },
        { time: at(40), value: 20 },
      ],
    });
    expect(runs()).toBe(1);
  });

  it("breaks after 3 steps in 1h and in 1d, not before", () => {
    const hour = (n: number) => new Date(T0 + n * 3_600_000).toISOString();
    draw({
      resolution: "1h",
      label: "t",
      points: [
        { time: hour(0), value: 1 },
        { time: hour(3), value: 2 },
        { time: hour(7), value: 3 },
      ],
    });
    expect(runs()).toBe(2);
    cleanup();
    const day = (n: number) => new Date(T0 + n * 86_400_000).toISOString();
    draw({
      resolution: "1d",
      label: "t",
      points: [
        { time: day(0), value: 1 },
        { time: day(3), value: 2 },
        { time: day(7), value: 3 },
      ],
    });
    expect(runs()).toBe(2);
  });

  it("moves the readout point by point with the arrow keys: time, value, min, max", () => {
    draw({
      resolution: "1h",
      unit: "°C",
      label: "Temperature",
      points: [
        { time: at(0), value: 20, min: 19, max: 21 },
        { time: at(60), value: 22, min: 21, max: 23 },
        { time: at(120), value: 24, min: 23, max: 25 },
      ],
    });
    const chart = screen.getByRole("img", { name: "Temperature" });
    const readout = screen.getByTestId("history-readout");
    expect(readout.textContent).toBe("");
    fireEvent.keyDown(chart, { key: "ArrowLeft" }); // from the last point
    expect(readout.textContent).toContain("22");
    expect(readout.textContent).toContain("Min");
    expect(readout.textContent).toContain("21");
    expect(readout.textContent).toContain("Max");
    expect(readout.textContent).toContain("23");
    fireEvent.keyDown(chart, { key: "ArrowLeft" });
    expect(readout.textContent).toContain("20");
    fireEvent.keyDown(chart, { key: "ArrowLeft" }); // stays on the first
    expect(readout.textContent).toContain("20");
    fireEvent.keyDown(chart, { key: "ArrowRight" });
    expect(readout.textContent).toContain("22");
    fireEvent.focusOut(chart);
    expect(readout.textContent).toBe("");
  });

  it("names a daily point by its UTC date, west of UTC too", () => {
    const zone = process.env.TZ;
    process.env.TZ = "America/Los_Angeles"; // 00:00Z is the evening before there
    try {
      draw({
        resolution: "1d",
        label: "Temperature",
        points: [
          { time: "2026-12-13T00:00:00.000Z", value: 20, min: 19, max: 21 },
          { time: "2026-12-14T00:00:00.000Z", value: 22, min: 21, max: 23 },
        ],
      });
      const chart = screen.getByRole("img", { name: "Temperature" });
      fireEvent.keyDown(chart, { key: "ArrowLeft" }); // the last point
      fireEvent.keyDown(chart, { key: "ArrowLeft" }); // the first
      expect(screen.getByTestId("history-readout").textContent).toContain("Dec 13, 2026");
    } finally {
      if (zone === undefined) delete process.env.TZ;
      else process.env.TZ = zone;
    }
  });

  it("says there is no data for no points", () => {
    draw({ resolution: "raw", label: "t", points: [] });
    expect(screen.getByText("No data for this period")).toBeTruthy();
    expect(document.querySelector("svg")).toBeNull();
  });

  it("uses no raw colour", () => {
    draw({
      resolution: "1d",
      label: "t",
      points: [
        { time: at(0), value: 1, min: 0, max: 2 },
        { time: at(1440), value: 2, min: 1, max: 3 },
      ],
    });
    expect(document.body.innerHTML).not.toMatch(/#[0-9a-fA-F]{3,8}\b|rgb\(/);
  });
});
