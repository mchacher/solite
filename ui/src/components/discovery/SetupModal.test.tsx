import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/preact";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { useZones } from "../../store/useZones";
import { device, light, mockApi, resetStores, zone } from "../../test-utils";
import { SetupModal } from "./SetupModal";

beforeEach(() => {
  useZones.setState({
    tree: [zone("root", "Home", [zone("garage", "Garage", [], "root")])],
    loading: false,
    error: null,
  });
});

afterEach(() => {
  cleanup();
  resetStores();
  vi.unstubAllGlobals();
});

const PROPOSAL = {
  type: "light_onoff",
  name: "Garage relay",
  dataBindings: [{ deviceDataId: "d1", alias: "state" }],
  orderBindings: [{ deviceOrderId: "o1", alias: "state" }],
};
const RECIPE = (installed: boolean, params: unknown) => ({
  recipeId: "motion-light",
  name: "Light on motion",
  description: "Turns the lights on",
  repo: "solite-recipes/motion-light",
  installed,
  params,
});

function open(extra: Record<string, unknown> = {}) {
  const api = mockApi({
    "GET /api/v1/devices/dev1/equipment-proposal": { body: PROPOSAL },
    "POST /api/v1/equipments": { status: 201, body: light("new", "Garage relay", "garage", false) },
    "POST /api/v1/equipments/new/data-bindings": { status: 201, body: {} },
    "POST /api/v1/equipments/new/order-bindings": { status: 201, body: {} },
    "GET /api/v1/equipments": { body: [] },
    "GET /api/v1/recipe-instances": { body: [] },
    "GET /api/v1/recipes": { body: [] },
    ...extra,
  } as never);
  render(<SetupModal device={device("dev1", "Relay")} onClose={() => undefined} />);
  return api;
}

async function createInGarage() {
  await screen.findByText(/light_onoff|Light/i);
  fireEvent.change(screen.getByRole("combobox"), { target: { value: "garage" } });
  fireEvent.click(screen.getByRole("button", { name: "Create the equipment" }));
}

describe("SetupModal (spec 063)", () => {
  it("creates the proposed equipment in the room, with its bindings", async () => {
    const api = open({ "GET /api/v1/zones/garage/recipe-proposals": { body: [] } });
    await createInGarage();
    await screen.findByText("No automation fits this room yet.");
    const keys = api.calls.map((c) => c.key);
    expect(keys).toContain("POST /api/v1/equipments");
    expect(api.calls.find((c) => c.key === "POST /api/v1/equipments")?.body).toEqual({
      name: "Garage relay",
      type: "light_onoff",
      zoneId: "garage",
    });
    expect(keys).toContain("POST /api/v1/equipments/new/data-bindings");
    expect(keys).toContain("POST /api/v1/equipments/new/order-bindings");
  });

  it("installs a recipe it does not hold, then creates the instance from the room", async () => {
    const api = open({
      "GET /api/v1/zones/garage/recipe-proposals": [
        { body: [RECIPE(false, null)] },
        { body: [RECIPE(true, { zone: "garage", lights: ["new"] })] },
        { body: [] },
      ],
      "POST /api/v1/plugins/install": { body: { success: true } },
      "POST /api/v1/recipe-instances": { status: 201, body: { id: "i1" } },
    });
    await createInGarage();
    fireEvent.click(await screen.findByRole("button", { name: "Add" }));
    await screen.findByText("1 automation(s) added.");
    const keys = api.calls.map((c) => c.key);
    expect(keys.indexOf("POST /api/v1/plugins/install")).toBeLessThan(
      keys.indexOf("POST /api/v1/recipe-instances"),
    );
    expect(api.calls.find((c) => c.key === "POST /api/v1/plugins/install")?.body).toEqual({
      repo: "solite-recipes/motion-light",
    });
    expect(api.calls.find((c) => c.key === "POST /api/v1/recipe-instances")?.body).toEqual({
      recipeId: "motion-light",
      params: { zone: "garage", lights: ["new"] },
    });
  });

  it("reuses the room it made when the creation is retried", async () => {
    const api = open({
      "POST /api/v1/zones": { status: 201, body: { id: "annex", name: "Annex" } },
      "GET /api/v1/zones": { body: [] },
      "POST /api/v1/equipments": [
        { status: 500, body: { error: "boom" } },
        { status: 201, body: light("new", "Garage relay", "annex", false) },
      ],
      "GET /api/v1/zones/annex/recipe-proposals": { body: [] },
    });
    await screen.findByText(/light_onoff|Light/i);
    fireEvent.change(screen.getByRole("combobox"), { target: { value: "__new__" } });
    fireEvent.input(screen.getByLabelText("Name of the new room"), { target: { value: "Annex" } });
    const create = () =>
      fireEvent.click(screen.getByRole("button", { name: "Create the equipment" }));
    create();
    await waitFor(() =>
      expect(api.calls.filter((c) => c.key === "POST /api/v1/equipments")).toHaveLength(1),
    );
    await waitFor(() =>
      expect(
        (screen.getByRole("button", { name: "Create the equipment" }) as HTMLButtonElement)
          .disabled,
      ).toBe(false),
    );
    create();
    await screen.findByText("No automation fits this room yet.");
    expect(api.calls.filter((c) => c.key === "POST /api/v1/zones")).toHaveLength(1);
  });

  it("shows the reason of a failed install and creates no instance", async () => {
    const api = open({
      "GET /api/v1/zones/garage/recipe-proposals": { body: [RECIPE(false, null)] },
      "POST /api/v1/plugins/install": {
        status: 409,
        body: { error: "Not enough memory for motion-light" },
      },
    });
    await createInGarage();
    fireEvent.click(await screen.findByRole("button", { name: "Add" }));
    await screen.findByText(/Not enough memory/);
    expect(api.calls.some((c) => c.key === "POST /api/v1/recipe-instances")).toBe(false);
    expect((screen.getByRole("button", { name: "Add" }) as HTMLButtonElement).disabled).toBe(false);
  });

  it("creates a new room first when asked", async () => {
    const api = open({
      "POST /api/v1/zones": { status: 201, body: { id: "annex", name: "Annex" } },
      "GET /api/v1/zones": { body: [] },
      "GET /api/v1/zones/annex/recipe-proposals": { body: [] },
    });
    await screen.findByText(/light_onoff|Light/i);
    fireEvent.change(screen.getByRole("combobox"), { target: { value: "__new__" } });
    fireEvent.input(screen.getByLabelText("Name of the new room"), { target: { value: "Annex" } });
    fireEvent.click(screen.getByRole("button", { name: "Create the equipment" }));
    await waitFor(() =>
      expect(api.calls.find((c) => c.key === "POST /api/v1/equipments")?.body).toMatchObject({
        zoneId: "annex",
      }),
    );
  });

  it("says so when the box has nothing to propose", async () => {
    mockApi({ "GET /api/v1/devices/dev1/equipment-proposal": { status: 404 } });
    render(<SetupModal device={device("dev1", "Relay")} onClose={() => undefined} />);
    await screen.findByText(/nothing to propose/);
  });
});
