import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/preact";
import { afterEach, describe, expect, it, vi } from "vitest";
import {
  aggregate,
  equipment,
  light,
  mockApi,
  motionLightRecipe,
  recipeInstance,
  resetStores,
} from "../../test-utils";
import { useEquipments } from "../../store/useEquipments";
import { RecipeSettings } from "./RecipeSettings";

afterEach(() => {
  cleanup();
  resetStores();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

const lights = [
  light("l1", "Garage light", "garage", false),
  light("l2", "Workshop", "garage", false),
];

function renderSettings(
  params: Record<string, unknown> = { zone: "garage", lights: ["l1"], timeout: "20m" },
  extra: { onClose?: () => void; onDuplicate?: () => void; luminosity?: boolean } = {},
) {
  useEquipments.setState({ equipments: lights });
  const onClose = extra.onClose ?? vi.fn();
  render(
    <RecipeSettings
      instance={recipeInstance("i1", params)}
      recipe={motionLightRecipe()}
      zoneId="garage"
      zoneEquipments={lights}
      aggregate={extra.luminosity ? aggregate({ luminosity: 120 }) : undefined}
      context="Garage light"
      alarm={false}
      onClose={onClose}
      onDuplicate={extra.onDuplicate ?? vi.fn()}
    />,
  );
  return onClose;
}

function phone() {
  vi.stubGlobal("matchMedia", (query: string) => ({
    matches: query.includes("max-width"),
    addEventListener: () => {},
    removeEventListener: () => {},
  }));
}

describe("RecipeSettings", () => {
  it("a dialog filled from the instance, Save sends the params and closes", async () => {
    const api = mockApi({
      "PUT /api/v1/recipe-instances/i1": { body: recipeInstance("i1", {}) },
      "GET /api/v1/recipe-instances": { body: [] },
    });
    const onClose = renderSettings();
    const dialog = screen.getByRole("dialog", { name: "Settings of Motion Light" });
    expect(dialog.textContent).toContain("Motion Light, Garage light");
    expect((screen.getByLabelText("Timeout") as HTMLInputElement).value).toBe("20");
    fireEvent.input(screen.getByLabelText("Timeout"), { target: { value: "5" } });
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(onClose).toHaveBeenCalled());
    expect(api.calls[0]).toEqual({
      key: "PUT /api/v1/recipe-instances/i1",
      body: {
        params: { zone: "garage", lights: ["l1"], timeout: "5m", luxThreshold: "", buttons: [] },
      },
    });
  });

  it("on a phone it is a full page with a Back button", () => {
    phone();
    const onClose = renderSettings();
    const page = screen.getByRole("dialog", { name: "Settings of Motion Light" });
    expect(page.className).toContain("fixed inset-0");
    expect(screen.queryByTestId("recipe-settings-backdrop")).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Back" }));
    expect(onClose).toHaveBeenCalled();
  });

  it("Delete is confirmed, then sends DELETE; Duplicate, away from Save, hands over to the modal", async () => {
    const api = mockApi({
      "DELETE /api/v1/recipe-instances/i1": { status: 204 },
      "GET /api/v1/recipe-instances": { body: [] },
    });
    const confirm = vi.spyOn(window, "confirm").mockReturnValueOnce(false).mockReturnValue(true);
    const onDuplicate = vi.fn();
    const onClose = renderSettings(undefined, { onDuplicate });
    fireEvent.click(screen.getByRole("button", { name: "Duplicate" }));
    expect(onDuplicate).toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: "Delete" }));
    expect(confirm).toHaveBeenCalledTimes(1);
    expect(api.count("DELETE /api/v1/recipe-instances/i1")).toBe(0); // refused: nothing sent
    fireEvent.click(screen.getByRole("button", { name: "Delete" }));
    await waitFor(() => expect(api.count("DELETE /api/v1/recipe-instances/i1")).toBe(1));
    await waitFor(() => expect(onClose).toHaveBeenCalled());
  });

  it("spec 060 inside the dialog: a required slot left empty is refused, the lux threshold and the buttons show as before", () => {
    renderSettings({ zone: "garage", lights: [] }, { luminosity: true });
    expect(screen.getByLabelText("Lux threshold")).toBeTruthy();
    expect(screen.queryByText("Buttons")).toBeNull(); // the home has no button equipment
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    expect(screen.getByRole("alert").textContent).toBe("Lights is required");
    cleanup();
    useEquipments.setState({
      equipments: [...lights, equipment("b1", "Switch", "button", "hall")],
    });
    render(
      <RecipeSettings
        instance={recipeInstance("i1", { zone: "garage", lights: ["l1"] })}
        recipe={motionLightRecipe()}
        zoneId="garage"
        zoneEquipments={lights}
        aggregate={undefined}
        context=""
        alarm={false}
        onClose={vi.fn()}
        onDuplicate={vi.fn()}
      />,
    );
    expect(screen.getByText("Buttons")).toBeTruthy();
    expect(screen.queryByLabelText("Lux threshold")).toBeNull();
  });
});
