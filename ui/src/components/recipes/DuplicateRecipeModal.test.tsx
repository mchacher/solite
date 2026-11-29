import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/preact";
import { afterEach, describe, expect, it, vi } from "vitest";
import {
  light,
  mockApi,
  motionLightRecipe,
  recipeInstance,
  resetStores,
  zone,
} from "../../test-utils";
import { useEquipments } from "../../store/useEquipments";
import { useZones } from "../../store/useZones";
import { DuplicateRecipeModal } from "./DuplicateRecipeModal";

afterEach(() => {
  cleanup();
  resetStores();
  vi.unstubAllGlobals();
});

const instance = recipeInstance("i1", {
  zone: "garage",
  lights: ["l1"],
  timeout: "20m",
});

function renderModal(onClose: () => void = vi.fn()) {
  useZones.setState({
    tree: [zone("garage", "Garage"), zone("kitchen", "Kitchen"), zone("cellar", "Cellar")],
  });
  useEquipments.setState({
    equipments: [
      light("l1", "Garage light", "garage", false),
      light("k1", "Kitchen light", "kitchen", false),
    ],
  });
  render(
    <DuplicateRecipeModal
      instance={instance}
      recipe={motionLightRecipe()}
      sourceZoneId="garage"
      onClose={onClose}
    />,
  );
  return onClose;
}

const pick = (name: string) => {
  const select = screen.getByLabelText("Target zone") as HTMLSelectElement;
  const option = Array.from(select.options).find((o) => o.textContent === name)!;
  fireEvent.change(select, { target: { value: option.value } });
};

describe("DuplicateRecipeModal", () => {
  it("lists the other zones and makes the same instance in the one picked: POST with the params and the zone", async () => {
    const api = mockApi({
      "POST /api/v1/recipe-instances": { body: recipeInstance("i2", {}) },
      "GET /api/v1/recipe-instances": { body: [] },
    });
    const onClose = renderModal();
    const select = screen.getByLabelText("Target zone") as HTMLSelectElement;
    expect(Array.from(select.options).map((o) => o.textContent)).toEqual([
      "Select",
      "Kitchen",
      "Cellar",
    ]); // the instance's own zone is not offered
    pick("Kitchen");
    // The only compatible light of the kitchen is chosen.
    expect((screen.getByLabelText("Lights") as HTMLSelectElement).value).toBe("k1");
    fireEvent.click(screen.getByRole("button", { name: "Duplicate" }));
    await waitFor(() => expect(onClose).toHaveBeenCalled());
    expect(api.calls[0]).toEqual({
      key: "POST /api/v1/recipe-instances",
      body: {
        recipeId: "motion-light",
        params: { zone: "kitchen", lights: ["k1"], timeout: "20m" },
      },
    });
  });

  it("a live equipment update keeps the light chosen", async () => {
    mockApi({});
    renderModal();
    useEquipments.setState({
      equipments: [
        light("l1", "Garage light", "garage", false),
        light("k1", "Kitchen light", "kitchen", false),
        light("k2", "Kitchen lamp", "kitchen", false),
      ],
    });
    pick("Kitchen");
    const lights = screen.getByLabelText("Lights") as HTMLSelectElement;
    fireEvent.change(lights, { target: { value: "k2" } });
    // A state event replaces the equipments' array.
    useEquipments.setState({
      equipments: [
        light("l1", "Garage light", "garage", true),
        light("k1", "Kitchen light", "kitchen", false),
        light("k2", "Kitchen lamp", "kitchen", false),
      ],
    });
    await act(async () => {
      await new Promise((r) => setTimeout(r, 20));
    });
    expect((screen.getByLabelText("Lights") as HTMLSelectElement).value).toBe("k2");
  });

  it("the box's refusal stays in the dialog", async () => {
    mockApi({
      "POST /api/v1/recipe-instances": {
        status: 400,
        body: { error: "Invalid params: At least one light is required" },
      },
    });
    const onClose = renderModal();
    pick("Kitchen");
    fireEvent.click(screen.getByRole("button", { name: "Duplicate" }));
    await waitFor(() =>
      expect(screen.getByRole("alert").textContent).toContain("At least one light is required"),
    );
    expect(onClose).not.toHaveBeenCalled();
    expect(screen.getByRole("dialog", { name: "Duplicate recipe" })).toBeTruthy();
  });

  it("a target zone with no equipment for a slot: the slot is left empty, and the box's refusal of the required one is shown", async () => {
    const api = mockApi({
      "POST /api/v1/recipe-instances": {
        status: 400,
        body: { error: "Invalid params: At least one light is required" },
      },
    });
    renderModal();
    pick("Cellar");
    expect(screen.getByText("No compatible equipment in this zone")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Duplicate" }));
    await waitFor(() => expect(screen.getByRole("alert")).toBeTruthy());
    expect(api.calls[0].body).toEqual({
      recipeId: "motion-light",
      params: { zone: "cellar", timeout: "20m" },
    });
    expect(screen.getByRole("alert").textContent).toContain("At least one light is required");
  });
});

describe("DuplicateRecipeModal, an optional list slot saved empty", () => {
  it("is neither offered nor filled: the copy gets no button the original never had", () => {
    useZones.setState({ tree: [zone("garage", "Garage"), zone("kitchen", "Kitchen")] });
    useEquipments.setState({
      equipments: [
        light("l1", "Garage light", "garage", false),
        light("k1", "Kitchen light", "kitchen", false),
      ],
    });
    render(
      <DuplicateRecipeModal
        instance={recipeInstance("i1", { zone: "garage", lights: ["l1"], buttons: [] })}
        recipe={motionLightRecipe()}
        sourceZoneId="garage"
        onClose={vi.fn()}
      />,
    );
    fireEvent.change(screen.getByLabelText("Target zone"), { target: { value: "kitchen" } });
    expect(screen.getByLabelText("Lights")).toBeTruthy();
    expect(screen.queryByLabelText("Buttons")).toBeNull();
    expect(screen.queryByText(/No compatible equipment/)).toBeNull();
  });
});
