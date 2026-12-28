import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/preact";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { dataBinding, mockApi, resetStores, sensor } from "../../test-utils";
import { HistoryPanel } from "./HistoryPanel";

beforeEach(resetStores);

afterEach(() => {
  cleanup();
  resetStores();
});

const eq = sensor("s", "Garage sensor", "garage");
const URL = (alias: string, from: string) =>
  `GET /api/v1/history/s/${alias}?from=${from}&aggregation=auto`;
const POINTS = {
  points: [
    { time: "2026-12-13T08:00:00.000Z", value: 20 },
    { time: "2026-12-13T08:05:00.000Z", value: 21 },
  ],
  resolution: "raw",
};

describe("HistoryPanel (spec 116, R4)", () => {
  it("shows one row per alias, the first open, 24 h asked with aggregation=auto", async () => {
    const api = mockApi({
      [URL("temperature", "-24h")]: { body: POINTS },
    });
    render(
      <HistoryPanel
        equipmentId="s"
        bindings={eq.dataBindings}
        aliases={["temperature", "humidity"]}
      />,
    );
    expect(screen.getByText("Temperature")).toBeTruthy();
    expect(screen.getByText("Humidity")).toBeTruthy();
    await waitFor(() => expect(screen.getByRole("img", { name: "Temperature" })).toBeTruthy());
    expect(api.calls.map((c) => c.key)).toEqual([URL("temperature", "-24h")]);
    expect(screen.getByText("(°C)")).toBeTruthy();
    expect(screen.getByText(/5 min/)).toBeTruthy();
  });

  it("asks from=-365d for a year and names the daily resolution", async () => {
    const api = mockApi({
      [URL("temperature", "-24h")]: { body: POINTS },
      [URL("temperature", "-365d")]: {
        body: {
          points: [
            { time: "2026-12-12T00:00:00.000Z", value: 5, min: 2, max: 8 },
            { time: "2026-12-13T00:00:00.000Z", value: 6, min: 3, max: 9 },
          ],
          resolution: "1d",
        },
      },
    });
    render(<HistoryPanel equipmentId="s" bindings={eq.dataBindings} aliases={["temperature"]} />);
    await waitFor(() => expect(screen.getByRole("img")).toBeTruthy());
    fireEvent.click(screen.getByRole("button", { name: "1y" }));
    await waitFor(() => expect(api.count(URL("temperature", "-365d"))).toBe(1));
    await waitFor(() => expect(screen.getByText(/Daily/)).toBeTruthy());
  });

  it("opens another row on a click and closes the open one", async () => {
    mockApi({
      [URL("temperature", "-24h")]: { body: POINTS },
      [URL("humidity", "-24h")]: { body: POINTS },
    });
    render(
      <HistoryPanel
        equipmentId="s"
        bindings={eq.dataBindings}
        aliases={["temperature", "humidity"]}
      />,
    );
    await waitFor(() => expect(screen.getByRole("img", { name: "Temperature" })).toBeTruthy());
    fireEvent.click(screen.getByRole("button", { name: /Humidity/ }));
    await waitFor(() => expect(screen.getByRole("img", { name: "Humidity" })).toBeTruthy());
    expect(screen.queryByRole("img", { name: "Temperature" })).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: /Humidity/ }));
    expect(screen.queryByRole("img")).toBeNull();
  });

  it("shows no panel without an alias", () => {
    mockApi({});
    const { container } = render(
      <HistoryPanel equipmentId="s" bindings={eq.dataBindings} aliases={[]} />,
    );
    expect(container.innerHTML).toBe("");
  });

  it("shows the error text when the API refuses", async () => {
    mockApi({
      [URL("temperature", "-24h")]: { status: 400, body: { error: "history is unreadable" } },
    });
    render(<HistoryPanel equipmentId="s" bindings={eq.dataBindings} aliases={["temperature"]} />);
    await waitFor(() => expect(screen.getByText("history is unreadable")).toBeTruthy());
  });

  it("says there is no data for an empty answer", async () => {
    mockApi({ [URL("temperature", "-24h")]: { body: { points: [], resolution: "raw" } } });
    render(<HistoryPanel equipmentId="s" bindings={eq.dataBindings} aliases={["temperature"]} />);
    await waitFor(() => expect(screen.getByText("No data for this period")).toBeTruthy());
  });

  it("tells two series of one category apart by their alias", () => {
    mockApi({});
    const two = [
      dataBinding("temperature", "temperature", 20, { equipmentId: "s", unit: "°C" }),
      dataBinding("setpoint", "temperature", 19, { equipmentId: "s", unit: "°C" }),
    ];
    render(<HistoryPanel equipmentId="s" bindings={two} aliases={["temperature", "setpoint"]} />);
    expect(screen.getByText("Temperature (setpoint)")).toBeTruthy();
    expect(screen.getByText("Temperature (temperature)")).toBeTruthy();
  });
});
