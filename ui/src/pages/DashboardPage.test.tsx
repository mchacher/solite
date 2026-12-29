// The dashboard page (spec 075): its states, the grid in order, and
// the tile that goes with its equipment.
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/preact";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { asStandardUser, dashboardWidget, mockApi, resetStores, zone } from "../test-utils";
import { OrderNotice } from "../components/layout/OrderNotice";
import { useEquipments } from "../store/useEquipments";
import { useSowel } from "../store/useSowel";
import { useZones } from "../store/useZones";
import { equipmentWidget, light } from "../components/dashboard/tile-fixtures";
import { DashboardPage } from "./DashboardPage";

beforeEach(() => {
  useZones.setState({ tree: [zone("root", "Home", [zone("z", "Room", [], "root")])] });
});

afterEach(() => {
  cleanup();
  resetStores();
  vi.unstubAllGlobals();
});

const lamps = [light("l1", "Lamp one", "z", false), light("l2", "Lamp two", "z", true)];

describe("DashboardPage", () => {
  it("shows a spinner, then the empty state with the add button for the administrator", async () => {
    mockApi({ "GET /api/v1/dashboard/widgets": { body: [] } });
    render(<DashboardPage />);
    expect(screen.getByRole("status")).toBeTruthy();
    expect(await screen.findByText("No widgets configured")).toBeTruthy();
    expect(screen.getByText("Add widgets to create your custom dashboard.")).toBeTruthy();
    expect(screen.getByRole("button", { name: "Add a widget" })).toBeTruthy();
  });

  it("says why a load failed and loads again on Retry", async () => {
    const api = mockApi({
      "GET /api/v1/dashboard/widgets": [
        { status: 500, body: { error: "Storage unreadable" } },
        { body: [] },
      ],
    });
    render(<DashboardPage />);
    expect(await screen.findByText("An error occurred")).toBeTruthy();
    fireEvent.click(await screen.findByRole("button", { name: "Retry" }));
    expect(await screen.findByText("No widgets configured")).toBeTruthy();
    expect(api.count("GET /api/v1/dashboard/widgets")).toBe(2);
  });

  it("shows the tiles in the box's order", async () => {
    useEquipments.setState({ equipments: lamps });
    mockApi({
      "GET /api/v1/dashboard/widgets": {
        body: [equipmentWidget("w2", "l2"), equipmentWidget("w1", "l1")],
      },
    });
    render(<DashboardPage />);
    await screen.findByText("Lamp two");
    const names = screen.getAllByText(/^Lamp /).map((n) => n.textContent);
    expect(names).toEqual(["Lamp two", "Lamp one"]);
  });

  it("adds the first widget through the add window", async () => {
    useEquipments.setState({ equipments: lamps });
    const api = mockApi({
      "GET /api/v1/dashboard/widgets": { body: [] },
      "POST /api/v1/dashboard/widgets": { status: 201, body: equipmentWidget("w1", "l1") },
    });
    render(<DashboardPage />);
    fireEvent.click(await screen.findByRole("button", { name: "Add a widget" }));
    const select = (await screen.findAllByRole("combobox"))[0] as HTMLSelectElement;
    fireEvent.change(select, { target: { value: "z" } });
    fireEvent.click(await screen.findByText("Lamp one"));
    await waitFor(() => expect(api.count("POST /api/v1/dashboard/widgets")).toBe(1));
    expect(api.calls.find((c) => c.key.startsWith("POST"))!.body).toEqual({
      type: "equipment",
      equipmentId: "l1",
    });
  });

  it("shows the box's refusal when the dashboard is full", async () => {
    useEquipments.setState({ equipments: lamps });
    mockApi({
      "GET /api/v1/dashboard/widgets": { body: [] },
      "POST /api/v1/dashboard/widgets": { status: 409, body: { error: "Dashboard is full" } },
    });
    render(<DashboardPage />);
    fireEvent.click(await screen.findByRole("button", { name: "Add a widget" }));
    fireEvent.change((await screen.findAllByRole("combobox"))[0], { target: { value: "z" } });
    fireEvent.click(await screen.findByText("Lamp one"));
    expect((await screen.findByRole("alert")).textContent).toBe("Dashboard is full");
  });

  it("shows a refused rename on the page's line, not silently", async () => {
    useEquipments.setState({ equipments: lamps });
    mockApi({
      "GET /api/v1/dashboard/widgets": { body: [equipmentWidget("w1", "l1")] },
      "PATCH /api/v1/dashboard/widgets/w1": {
        status: 400,
        body: { error: "The label is too long" },
      },
    });
    render(<DashboardPage />);
    await screen.findByText("Lamp one");
    fireEvent.click(screen.getByRole("button", { name: "Edit the dashboard" }));
    const rename = await waitFor(() => {
      const el = document.querySelector("button.cursor-text");
      if (!el) throw new Error("not yet");
      return el;
    });
    fireEvent.click(rename);
    const field = document.querySelector("input[type='text'], input:not([type])")!;
    fireEvent.input(field, { target: { value: "x".repeat(70) } });
    fireEvent.keyDown(field, { key: "Enter" });
    expect((await screen.findByRole("alert")).textContent).toBe("The label is too long");
  });

  it("attached to Sowel (spec 100): Edit and the customize button are there, and the tiles act", async () => {
    useSowel.setState({
      link: {
        attached: true,
        name: "Sowel",
        url: "http://x",
        attachedAt: null,
        boxAddress: null,
        boxName: null,
        connected: false,
      },
    });
    useEquipments.setState({ equipments: lamps });
    const api = mockApi({
      "GET /api/v1/dashboard/widgets": { body: [equipmentWidget("w1", "l1")] },
      "POST /api/v1/equipments/l1/orders/state": { body: {} },
    });
    render(<DashboardPage />);
    await screen.findByText("Lamp one");
    expect(screen.getByRole("button", { name: "Edit" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Edit the dashboard" })).toBeTruthy();
    fireEvent.click(screen.getByTitle("Turn on"));
    await waitFor(() => expect(api.count("POST /api/v1/equipments/l1/orders/state")).toBe(1));
  });

  it("not attached: Edit and the customize button are there", async () => {
    useEquipments.setState({ equipments: lamps });
    mockApi({ "GET /api/v1/dashboard/widgets": { body: [equipmentWidget("w1", "l1")] } });
    render(<DashboardPage />);
    await screen.findByText("Lamp one");
    expect(screen.getByRole("button", { name: "Edit" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Edit the dashboard" })).toBeTruthy();
  });

  it("a standard user (spec 077): no Edit, no Edit the dashboard, and the tiles still act", async () => {
    asStandardUser();
    useEquipments.setState({ equipments: lamps });
    const api = mockApi({
      "GET /api/v1/dashboard/widgets": { body: [equipmentWidget("w1", "l1")] },
      "POST /api/v1/equipments/l1/orders/state": { body: {} },
    });
    render(<DashboardPage />);
    await screen.findByText("Lamp one");
    expect(screen.queryByRole("button", { name: "Edit" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Edit the dashboard" })).toBeNull();
    fireEvent.click(screen.getByTitle("Turn on"));
    await waitFor(() => expect(api.count("POST /api/v1/equipments/l1/orders/state")).toBe(1));
  });

  it("a standard user (spec 077): the empty state has the non-administrator text and no Add", async () => {
    asStandardUser();
    mockApi({ "GET /api/v1/dashboard/widgets": { body: [] } });
    render(<DashboardPage />);
    expect(await screen.findByText("No widgets configured")).toBeTruthy();
    expect(screen.getByText("The administrator has not configured any widgets yet.")).toBeTruthy();
    expect(screen.queryByText("Add widgets to create your custom dashboard.")).toBeNull();
    expect(screen.queryByRole("button", { name: "Add a widget" })).toBeNull();
  });

  it("drops the tile of an equipment that is removed", async () => {
    useEquipments.setState({ equipments: lamps });
    mockApi({
      "GET /api/v1/dashboard/widgets": {
        body: [equipmentWidget("w1", "l1"), equipmentWidget("w2", "l2")],
      },
    });
    render(<DashboardPage />);
    await screen.findByText("Lamp one");
    act(() => useEquipments.setState({ equipments: [lamps[1]] }));
    expect(screen.queryByText("Lamp one")).toBeNull();
    expect(screen.getByText("Lamp two")).toBeTruthy();
  });
});

describe("an order the box refuses", () => {
  it("is said on the dashboard", async () => {
    useEquipments.setState({ equipments: lamps });
    mockApi({
      "GET /api/v1/dashboard/widgets": { body: [equipmentWidget("w1", "l1")] },
      "POST /api/v1/equipments/l1/orders/state": {
        status: 502,
        body: { error: "The device did not answer" },
      },
    });
    render(
      <>
        <DashboardPage />
        <OrderNotice />
      </>,
    );
    await screen.findByText("Lamp one");
    fireEvent.click(screen.getByRole("button", { name: /turn on/i }));
    expect((await screen.findByRole("alert")).textContent).toBe(
      "Lamp one: The device did not answer",
    );
  });

  it("is said for a room order, with how many failed", async () => {
    useEquipments.setState({ equipments: lamps });
    mockApi({
      "GET /api/v1/dashboard/widgets": {
        body: [dashboardWidget("z1", { type: "zone", zoneId: "z", family: "lights" })],
      },
      "POST /api/v1/zones/z/orders/allLightsOff": { body: { executed: 1, errors: 1 } },
    });
    render(
      <>
        <DashboardPage />
        <OrderNotice />
      </>,
    );
    fireEvent.click(await screen.findByTitle("All lights off"));
    expect((await screen.findByRole("alert")).textContent).toBe("1 order failed");
  });
});
