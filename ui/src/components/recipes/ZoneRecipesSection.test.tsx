import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/preact";
import { afterEach, describe, expect, it, vi } from "vitest";
import {
  asStandardUser,
  light,
  mockApi,
  motionLightRecipe,
  recipeInstance,
  resetStores,
} from "../../test-utils";
import { useEquipments } from "../../store/useEquipments";
import { useModes } from "../../store/useModes";
import { useRecipes } from "../../store/useRecipes";
import { ZoneRecipesSection } from "./ZoneRecipesSection";

afterEach(() => {
  cleanup();
  resetStores();
  vi.unstubAllGlobals();
});

const garageLight = light("l1", "Garage light", "garage", false);

function renderSection() {
  useEquipments.setState({ equipments: [garageLight] });
  render(
    <ZoneRecipesSection
      zoneId="garage"
      zoneName="Garage"
      equipments={[garageLight]}
      aggregate={undefined}
    />,
  );
}

describe("ZoneRecipesSection", () => {
  it("shows the instances of the room only, with their count", () => {
    useRecipes.setState({
      recipes: [motionLightRecipe()],
      instances: [
        recipeInstance("a", { zone: "garage", lights: ["l1"] }),
        recipeInstance("b", { zone: "kitchen", lights: ["l9"] }),
        recipeInstance("c", { zone: "garage", lights: [] }, { recipeId: "other" }),
      ],
    });
    renderSection();
    expect(screen.getAllByTestId("recipe-row")).toHaveLength(2);
    // The Behaviours panel, its count, and the Recipes slice with its own count and its "+".
    expect(screen.getByRole("heading", { name: "Behaviors" })).toBeTruthy();
    expect(screen.getAllByText("2")).toHaveLength(2);
    expect(screen.getByText("Recipes")).toBeTruthy();
    expect(screen.getByRole("button", { name: "Add a recipe" })).toBeTruthy();
  });

  it("says the recipes could not be read, with a retry, once the read has failed twice", () => {
    useRecipes.setState({
      recipes: [],
      recipesLoaded: false,
      recipesFailed: true,
      instances: [recipeInstance("a", { zone: "garage", lights: ["l1"] })],
    });
    renderSection();
    expect(screen.getByText("The recipes could not be read")).toBeTruthy();
    expect(screen.getByRole("button", { name: "Retry" })).toBeTruthy();
    expect(screen.queryByText("No recipe is installed")).toBeNull();
  });

  it("the panel's count adds the modes configured for the room to its recipes (spec 071)", () => {
    useRecipes.setState({
      recipes: [motionLightRecipe()],
      instances: [recipeInstance("a", { zone: "garage", lights: ["l1"] })],
    });
    const stamp = "2026-11-29T00:00:00.000Z";
    useModes.setState({
      loaded: true,
      modes: [
        {
          id: "night",
          name: "Night",
          active: false,
          createdAt: stamp,
          updatedAt: stamp,
          impacts: [{ id: "i", modeId: "night", zoneId: "garage", actions: [] }],
        },
      ],
    });
    renderSection();
    expect(screen.getByText("Modes")).toBeTruthy();
    expect(screen.getByText("2")).toBeTruthy();
  });

  it("a standard user (spec 077): no Add a recipe, no Modes slice, the modes out of the count", () => {
    asStandardUser();
    useRecipes.setState({
      recipes: [motionLightRecipe()],
      recipesLoaded: true,
      instances: [recipeInstance("a", { zone: "garage", lights: ["l1"] })],
    });
    const stamp = "2026-11-29T00:00:00.000Z";
    useModes.setState({
      loaded: true,
      modes: [
        {
          id: "night",
          name: "Night",
          active: false,
          createdAt: stamp,
          updatedAt: stamp,
          impacts: [{ id: "i", modeId: "night", zoneId: "garage", actions: [] }],
        },
      ],
    });
    renderSection();
    expect(screen.getByText("Recipes")).toBeTruthy();
    expect(screen.queryByText("Modes")).toBeNull();
    expect(screen.queryByRole("button", { name: "Add a recipe" })).toBeNull();
    // One instance: the count is 1 (the panel's and the slice's), not 2.
    expect(screen.queryByText("2")).toBeNull();
    expect(screen.getAllByText("1")).toHaveLength(2);
    expect(screen.queryByRole("switch")).toBeNull();
  });

  it("a standard user (spec 077): no Add a recipe link in a room with none, no store link", () => {
    asStandardUser();
    useRecipes.setState({ recipes: [motionLightRecipe()], recipesLoaded: true, instances: [] });
    renderSection();
    expect(screen.getByText("No active recipes for Garage")).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Add a recipe" })).toBeNull();
    cleanup();
    useRecipes.setState({ recipes: [], recipesLoaded: true, instances: [] });
    renderSection();
    expect(screen.getByText("No recipe is installed")).toBeTruthy();
    expect(screen.queryByRole("link")).toBeNull();
  });

  it("two instances of one recipe read as one group, one of another stays a single row", () => {
    useRecipes.setState({
      recipes: [motionLightRecipe()],
      instances: [
        recipeInstance("a", { zone: "garage", lights: ["l1"] }),
        recipeInstance("b", { zone: "garage", lights: ["l1"] }),
        recipeInstance("c", { zone: "garage", lights: ["l1"] }, { recipeId: "other" }),
      ],
    });
    renderSection();
    const group = screen.getByRole("group", { name: "Motion Light" });
    expect(group.querySelectorAll('[data-testid="recipe-row"]')).toHaveLength(2);
    expect(screen.getAllByTestId("recipe-row")).toHaveLength(3);
    expect(screen.getAllByRole("group")).toHaveLength(1);
  });

  it("an empty room says so and offers to add a recipe, which opens the list, then the form in a dialog", () => {
    useRecipes.setState({
      recipes: [motionLightRecipe()],
      instances: [recipeInstance("b", { zone: "kitchen" })],
    });
    renderSection();
    expect(screen.getByText("No active recipes for Garage")).toBeTruthy();
    // The link opens the list of the recipes; picking one opens the form in a dialog.
    fireEvent.click(screen.getByText("Add a recipe"));
    fireEvent.click(screen.getByText("Motion Light"));
    expect(screen.getByRole("dialog", { name: "Motion Light" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Create" })).toBeTruthy();
    expect(screen.getByRole("checkbox", { name: "Garage light" })).toBeTruthy();
  });

  it("no recipe installed on the host: the kept instances are rows (recipe id, stopped), deletable, and the store is pointed to", () => {
    useRecipes.setState({
      recipes: [],
      recipesLoaded: true,
      instances: [
        recipeInstance("a", { zone: "garage" }, { enabled: false }),
        recipeInstance("b", { zone: "kitchen" }),
      ],
    });
    renderSection();
    expect(screen.getAllByTestId("recipe-row")).toHaveLength(1);
    expect(screen.getByText("motion-light")).toBeTruthy(); // the recipe id: no name to show
    expect(screen.getByText("Recipe not installed")).toBeTruthy();
    expect((screen.getByRole("switch") as HTMLButtonElement).disabled).toBe(true);
    expect(screen.getByRole("button", { name: "Delete" })).toBeTruthy();
    expect(screen.getAllByText("1")).toHaveLength(2); // the panel's count and the slice's
    expect(screen.queryByText("Add a recipe")).toBeNull();
    expect(screen.queryByTitle("Add a recipe")).toBeNull();
    expect(screen.getByText("No recipe is installed")).toBeTruthy();
    const link = screen.getByRole("link", { name: "Open the recipe store" });
    expect(link.getAttribute("href")).toBe("#/plugins");
  });

  it("no recipe installed and no instance: only the store hint, count 0", () => {
    useRecipes.setState({ recipes: [], recipesLoaded: true, instances: [] });
    renderSection();
    expect(screen.queryByTestId("recipe-row")).toBeNull();
    expect(screen.getByText("No recipe is installed")).toBeTruthy();
    expect(screen.getByText("0")).toBeTruthy();
    expect(screen.getByRole("heading", { name: "Behaviors" })).toBeTruthy();
  });
});

describe("ZoneRecipesSection, the recipes read", () => {
  it("reads the recipes and the instances again when the room page opens", async () => {
    const api = mockApi({
      "GET /api/v1/recipes": { body: [motionLightRecipe()] },
      "GET /api/v1/recipe-instances": { body: [] },
    });
    renderSection();
    await waitFor(() => expect(api.count("GET /api/v1/recipes")).toBe(1));
    expect(api.count("GET /api/v1/recipe-instances")).toBe(1);
    // The recipe installed since the page was last read is offered.
    expect((await screen.findAllByRole("button", { name: "Add a recipe" })).length).toBeGreaterThan(
      0,
    );
  });

  it("says nothing about a missing recipe until the recipes have been read once", () => {
    mockApi({}); // every read fails
    useRecipes.setState({
      recipes: [],
      recipesLoaded: false,
      instances: [recipeInstance("a", { zone: "garage", lights: ["l1"] })],
    });
    renderSection();
    expect(screen.queryByText("No recipe is installed")).toBeNull();
    expect(screen.queryByText("Recipe not installed")).toBeNull();
    expect(screen.queryByRole("button", { name: "Add a recipe" })).toBeNull();
  });

  it("says `No recipe is installed` once the read succeeded with none", async () => {
    mockApi({
      "GET /api/v1/recipes": { body: [] },
      "GET /api/v1/recipe-instances": { body: [] },
    });
    renderSection();
    expect(await screen.findByText("No recipe is installed")).toBeTruthy();
  });
});
