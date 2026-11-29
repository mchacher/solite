import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/preact";
import { afterEach, describe, expect, it, vi } from "vitest";
import { light, mockApi, motionLightRecipe, recipeInstance, resetStores } from "../../test-utils";
import { useEquipments } from "../../store/useEquipments";
import { AddRecipeForm } from "./AddRecipeForm";

afterEach(() => {
  cleanup();
  resetStores();
  vi.unstubAllGlobals();
});

const lights = [light("l1", "Garage light", "garage", false)];

function renderForm(onClose: () => void = vi.fn()) {
  useEquipments.setState({ equipments: lights });
  render(
    <AddRecipeForm
      zoneId="garage"
      recipes={[motionLightRecipe()]}
      initialRecipeId="motion-light"
      equipments={lights}
      aggregate={undefined}
      onClose={onClose}
    />,
  );
  return onClose;
}

describe("AddRecipeForm", () => {
  it("the picked recipe's form is in a dialog, Create sends it and closes", async () => {
    const api = mockApi({
      "POST /api/v1/recipe-instances": { body: recipeInstance("i9", {}) },
      "GET /api/v1/recipe-instances": { body: [] },
    });
    const onClose = renderForm();
    expect(screen.getByRole("dialog", { name: "Motion Light" })).toBeTruthy();
    fireEvent.click(screen.getByRole("checkbox", { name: "Garage light" }));
    fireEvent.click(screen.getByRole("button", { name: "Create" }));
    await waitFor(() => expect(onClose).toHaveBeenCalled());
    expect(api.calls[0]).toEqual({
      key: "POST /api/v1/recipe-instances",
      body: {
        recipeId: "motion-light",
        params: { zone: "garage", lights: ["l1"], timeout: "10m", luxThreshold: "", buttons: [] },
      },
    });
  });

  it("a refusal stays in the dialog, a required slot left empty is refused before any request", async () => {
    const api = mockApi({
      "POST /api/v1/recipe-instances": { status: 400, body: { error: "Invalid params: busy" } },
    });
    const onClose = renderForm();
    fireEvent.click(screen.getByRole("button", { name: "Create" }));
    expect(screen.getByRole("alert").textContent).toBe("Lights is required");
    expect(api.calls).toHaveLength(0);
    fireEvent.click(screen.getByRole("checkbox", { name: "Garage light" }));
    fireEvent.click(screen.getByRole("button", { name: "Create" }));
    await waitFor(() => expect(screen.getByRole("alert").textContent).toContain("busy"));
    expect(onClose).not.toHaveBeenCalled();
    expect(screen.getByRole("dialog", { name: "Motion Light" })).toBeTruthy();
  });
});
