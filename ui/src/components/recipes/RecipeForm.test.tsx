import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/preact";
import { afterEach, describe, expect, it, vi } from "vitest";
import {
  light,
  mockApi,
  motionLightRecipe,
  recipeInstance,
  resetStores,
  zone,
} from "../../test-utils";
import { setLanguage } from "../../i18n";
import { useEquipments } from "../../store/useEquipments";
import { useZones } from "../../store/useZones";
import { RecipeForm } from "./RecipeForm";

afterEach(() => {
  setLanguage("en");
  cleanup();
  resetStores();
  vi.unstubAllGlobals();
});

const recipe = motionLightRecipe();
const room = [
  light("l1", "Garage light", "garage", false),
  light("l2", "Workshop", "garage", true),
];

function renderForm(
  onClose = vi.fn(),
  instance = undefined as ReturnType<typeof recipeInstance> | undefined,
) {
  render(
    <RecipeForm
      recipe={recipe}
      zoneId="garage"
      equipments={room}
      aggregate={undefined}
      instance={instance}
      onClose={onClose}
    />,
  );
  return onClose;
}

describe("RecipeForm", () => {
  it("create: ticking the light and Create sends Sowel's body, then the form closes", async () => {
    const api = mockApi({
      "POST /api/v1/recipe-instances": { status: 201, body: recipeInstance("i1", {}) },
      "GET /api/v1/recipe-instances": { body: [] },
    });
    const onClose = renderForm();
    expect(screen.getByText("Turns the lights on with motion and off after a delay.")).toBeTruthy();
    expect((screen.getByLabelText("Timeout") as HTMLInputElement).value).toBe("10");
    expect(screen.queryByLabelText("Lux threshold")).toBeNull(); // the room has no luminosity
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

  it("a required slot left empty shows its name, and sends nothing", () => {
    const api = mockApi({});
    const onClose = renderForm();
    fireEvent.click(screen.getByRole("button", { name: "Create" }));
    expect(screen.getByRole("alert").textContent).toBe("Lights is required");
    expect(api.calls).toEqual([]);
    expect(onClose).not.toHaveBeenCalled();
  });

  it("a refusal shows the host's text under the form, which stays open with what was typed", async () => {
    mockApi({
      "POST /api/v1/recipe-instances": {
        status: 400,
        body: { error: "Invalid params: Timeout must be positive" },
      },
    });
    const onClose = renderForm();
    fireEvent.click(screen.getByRole("checkbox", { name: "Garage light" }));
    fireEvent.input(screen.getByLabelText("Timeout"), { target: { value: "0" } });
    fireEvent.click(screen.getByRole("button", { name: "Create" }));
    await waitFor(() =>
      expect(screen.getByRole("alert").textContent).toContain("Timeout must be positive"),
    );
    expect(onClose).not.toHaveBeenCalled();
    expect((screen.getByLabelText("Timeout") as HTMLInputElement).value).toBe("0");
    expect(
      (screen.getByRole("checkbox", { name: "Garage light" }) as HTMLInputElement).checked,
    ).toBe(true);
    expect((screen.getByRole("button", { name: "Create" }) as HTMLButtonElement).disabled).toBe(
      false,
    );
  });

  it("edit: the fields start from the params, and Save sends PUT {params}", async () => {
    const api = mockApi({
      "PUT /api/v1/recipe-instances/i1": { body: recipeInstance("i1", {}) },
      "GET /api/v1/recipe-instances": { body: [] },
    });
    const instance = recipeInstance("i1", {
      zone: "garage",
      lights: ["l2", "gone"],
      timeout: "20m",
    });
    const onClose = renderForm(vi.fn(), instance);
    expect((screen.getByRole("checkbox", { name: "Workshop" }) as HTMLInputElement).checked).toBe(
      true,
    );
    expect(
      (screen.getByRole("checkbox", { name: "Garage light" }) as HTMLInputElement).checked,
    ).toBe(false);
    expect((screen.getByLabelText("Timeout") as HTMLInputElement).value).toBe("20");
    fireEvent.input(screen.getByLabelText("Timeout"), { target: { value: "5" } });
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(onClose).toHaveBeenCalled());
    expect(api.calls[0]).toEqual({
      key: "PUT /api/v1/recipe-instances/i1",
      body: {
        params: { zone: "garage", lights: ["l2"], timeout: "5m", luxThreshold: "", buttons: [] },
      },
    });
  });
});

describe("RecipeForm, a saved instance's hidden slots and fractional minutes", () => {
  it("Save keeps the lux threshold and the buttons the room cannot show at that moment", async () => {
    const api = mockApi({
      "PUT /api/v1/recipe-instances/i1": { body: recipeInstance("i1", {}) },
      "GET /api/v1/recipe-instances": { body: [] },
    });
    const instance = recipeInstance("i1", {
      zone: "garage",
      lights: ["l2"],
      timeout: "20m",
      luxThreshold: 50,
      buttons: ["b1"],
    });
    const onClose = renderForm(vi.fn(), instance);
    expect(screen.queryByLabelText("Lux threshold")).toBeNull();
    fireEvent.input(screen.getByLabelText("Timeout"), { target: { value: "5" } });
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(onClose).toHaveBeenCalled());
    expect(api.calls[0].body).toEqual({
      params: {
        zone: "garage",
        lights: ["l2"],
        timeout: "5m",
        luxThreshold: 50,
        buttons: ["b1"],
      },
    });
  });

  it("half a minute is sent as 30s, which the host reads", async () => {
    const api = mockApi({
      "PUT /api/v1/recipe-instances/i1": { body: recipeInstance("i1", {}) },
      "GET /api/v1/recipe-instances": { body: [] },
    });
    const instance = recipeInstance("i1", { zone: "garage", lights: ["l2"], timeout: "20m" });
    const onClose = renderForm(vi.fn(), instance);
    fireEvent.input(screen.getByLabelText("Timeout"), { target: { value: "0.5" } });
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(onClose).toHaveBeenCalled());
    expect((api.calls[0].body as { params: { timeout: string } }).params.timeout).toBe("30s");
  });
});

describe("RecipeForm, a text slot and a slot hidden by hiddenWhen", () => {
  const info = {
    id: "text-recipe",
    name: "Text recipe",
    description: "Watches a state.",
    slots: [
      { id: "zone", name: "Zone", description: "", type: "zone" as const, required: true },
      {
        id: "stateValue",
        name: "Target value",
        description: "",
        type: "text" as const,
        required: true,
      },
      {
        id: "kind",
        name: "Start",
        description: "",
        type: "select" as const,
        required: true,
        defaultValue: "time",
        options: [
          { value: "time", label: "Fixed time" },
          { value: "sunrise", label: "Sunrise" },
        ],
      },
      {
        id: "at",
        name: "Start time",
        description: "",
        type: "time" as const,
        required: false,
        hiddenWhen: { slot: "kind", equals: ["sunrise", "sunset"] },
      },
    ],
  };

  it("a text slot is a text field, and a slot hides and shows with the select it names", async () => {
    const api = mockApi({
      "POST /api/v1/recipe-instances": { status: 201, body: recipeInstance("i2", {}) },
      "GET /api/v1/recipe-instances": { body: [] },
    });
    const onClose = vi.fn();
    render(
      <RecipeForm
        recipe={info}
        zoneId="garage"
        equipments={room}
        aggregate={undefined}
        onClose={onClose}
      />,
    );
    const target = screen.getByLabelText(/Target value/) as HTMLInputElement;
    expect(target.type).toBe("text");
    fireEvent.input(target, { target: { value: "open" } });
    expect((screen.getByLabelText("Start time") as HTMLInputElement).type).toBe("time");
    fireEvent.change(screen.getByLabelText(/^Start( \*)?$/), { target: { value: "sunrise" } });
    expect(screen.queryByLabelText("Start time")).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Create" }));
    await waitFor(() => expect(onClose).toHaveBeenCalled());
    expect(api.calls[0].body).toEqual({
      recipeId: "text-recipe",
      params: { zone: "garage", stateValue: "open", kind: "sunrise", at: "" },
    });
  });
});

describe("RecipeForm, a data-key slot", () => {
  const info = {
    id: "watch",
    name: "Watch",
    description: "Watches a data.",
    slots: [
      { id: "zone", name: "Zone", description: "", type: "zone" as const, required: true },
      {
        id: "equipment",
        name: "Equipment",
        description: "",
        type: "equipment" as const,
        required: true,
      },
      {
        id: "dataKey",
        name: "Data key",
        description: "",
        type: "data-key" as const,
        required: true,
      },
    ],
  };

  it("offers the aliases of the chosen equipment and sends the one picked", async () => {
    const api = mockApi({
      "POST /api/v1/recipe-instances": { status: 201, body: recipeInstance("i3", {}) },
      "GET /api/v1/recipe-instances": { body: [] },
    });
    const onClose = vi.fn();
    render(
      <RecipeForm
        recipe={info}
        zoneId="garage"
        equipments={room}
        aggregate={undefined}
        onClose={onClose}
      />,
    );
    const key = screen.getByLabelText(/Data key/) as HTMLSelectElement;
    expect(Array.from(key.options).map((o) => o.value)).toEqual([""]); // no equipment yet
    fireEvent.change(screen.getByLabelText(/^Equipment/), { target: { value: "l1" } });
    expect(Array.from(key.options).map((o) => o.value)).toEqual(["", "state"]);
    fireEvent.change(key, { target: { value: "state" } });
    fireEvent.click(screen.getByRole("button", { name: "Create" }));
    await waitFor(() => expect(onClose).toHaveBeenCalled());
    expect(api.calls[0].body).toEqual({
      recipeId: "watch",
      params: { zone: "garage", equipment: "l1", dataKey: "state" },
    });
  });
});

describe("RecipeForm, groups and equipments of other rooms (spec 060)", () => {
  const slot = (id: string, extra: Record<string, unknown> = {}) => ({
    id,
    name: id,
    description: "",
    type: "equipment" as const,
    required: false,
    ...extra,
  });
  const info = {
    id: "grouped",
    name: "Grouped",
    description: "",
    slots: [
      { id: "zone", name: "Zone", description: "", type: "zone" as const, required: true },
      slot("anywhere", { constraints: { crossZone: true } }),
      slot("here"),
      slot("below", { constraints: { includeDescendants: true } }),
      { ...slot("a1", { type: "text" }), group: "night" },
      { ...slot("a2", { type: "text" }), group: "night" },
      slot("tail", { type: "text" }),
    ],
    i18n: { fr: { name: "G", description: "", groups: { night: "Nuit" } } },
  };
  const home = [
    light("g1", "Garage light", "garage", false),
    light("k1", "Gate light", "yard", false),
    light("s1", "Shed light", "shed", false),
  ];

  const open = () => {
    useEquipments.setState({ equipments: home, loaded: true });
    useZones.setState({
      tree: [zone("garage", "Garage", [zone("shed", "Shed", [], "garage")]), zone("yard", "Yard")],
    });
    render(
      <RecipeForm
        recipe={info}
        zoneId="garage"
        equipments={[home[0]]}
        aggregate={undefined}
        onClose={vi.fn()}
      />,
    );
  };
  const optionsOf = (label: string) =>
    Array.from((screen.getByLabelText(label) as HTMLSelectElement).options).map((o) => o.text);

  it("a crossZone slot offers every room's equipments, the others the room's, or its sub-rooms'", () => {
    open();
    expect(optionsOf("anywhere")).toEqual([
      "Select",
      "Garage light",
      "Gate light (Yard)",
      "Shed light (Shed)",
    ]);
    expect(optionsOf("here")).toEqual(["Select", "Garage light"]);
    expect(optionsOf("below")).toEqual(["Select", "Garage light", "Shed light (Shed)"]);
  });

  it("the slots of one group sit under its title, the others stay outside", () => {
    open();
    const group = screen.getByRole("group", { name: "night" });
    expect(group.textContent).toContain("night");
    expect(group.querySelectorAll("input").length).toBe(2);
    expect(screen.getByLabelText("tail").closest('[role="group"]')).toBeNull();
  });
});

describe("RecipeForm, groups with i18n and hiddenWhen, cross-zone edit and data-key (spec 060)", () => {
  const text = (id: string, extra: Record<string, unknown> = {}) => ({
    id,
    name: id,
    description: "",
    type: "text" as const,
    required: false,
    ...extra,
  });
  const home = [light("g1", "Garage light", "garage", false), light("k1", "Gate", "yard", false)];
  const zoneSlot = {
    id: "zone",
    name: "Zone",
    description: "",
    type: "zone" as const,
    required: true,
  };
  const show = (recipe: Parameters<typeof RecipeForm>[0]["recipe"], instance?: never) => {
    useEquipments.setState({ equipments: home, loaded: true });
    useZones.setState({ tree: [zone("garage", "Garage"), zone("yard", "Yard")] });
    render(
      <RecipeForm
        recipe={recipe}
        zoneId="garage"
        equipments={[home[0]]}
        aggregate={undefined}
        instance={instance}
        onClose={vi.fn()}
      />,
    );
  };

  it("the group title is the language's, then the key", () => {
    const recipe = {
      id: "g",
      name: "G",
      description: "",
      slots: [zoneSlot, text("a1", { group: "night" }), text("b1", { group: "day" })],
      i18n: { fr: { name: "G", description: "", groups: { night: "Nuit" } } },
    };
    setLanguage("fr");
    show(recipe);
    expect(screen.getByRole("group", { name: "Nuit" })).toBeTruthy();
    expect(screen.getByRole("group", { name: "day" })).toBeTruthy();
  });

  it("a slot hidden by hiddenWhen leaves its group, an empty group is not shown", () => {
    const recipe = {
      id: "h",
      name: "H",
      description: "",
      slots: [
        zoneSlot,
        {
          id: "kind",
          name: "Kind",
          description: "",
          type: "select" as const,
          required: false,
          defaultValue: "a",
          options: [
            { value: "a", label: "A" },
            { value: "b", label: "B" },
          ],
        },
        text("t1", { group: "g1", hiddenWhen: { slot: "kind", equals: "a" } }),
        text("t2", { group: "g1" }),
        text("u1", { group: "g2", hiddenWhen: { slot: "kind", equals: "a" } }),
      ],
    };
    show(recipe);
    expect(screen.queryByLabelText("t1")).toBeNull();
    expect(screen.getByRole("group", { name: "g1" }).querySelectorAll("input").length).toBe(1);
    expect(screen.queryByRole("group", { name: "g2" })).toBeNull();
    fireEvent.change(screen.getByLabelText("Kind"), { target: { value: "b" } });
    expect(screen.getByRole("group", { name: "g1" }).querySelectorAll("input").length).toBe(2);
    expect(screen.getByRole("group", { name: "g2" })).toBeTruthy();
  });

  const watch = {
    id: "watch",
    name: "Watch",
    description: "",
    slots: [
      zoneSlot,
      {
        id: "gate",
        name: "Gate",
        description: "",
        type: "equipment" as const,
        required: true,
        constraints: { crossZone: true },
      },
      {
        id: "dataKey",
        name: "Data key",
        description: "",
        type: "data-key" as const,
        required: true,
      },
    ],
  };

  it("edit: an equipment of another room stays selected and goes back unchanged", async () => {
    const api = mockApi({
      "PUT /api/v1/recipe-instances/i9": { body: recipeInstance("i9", {}) },
      "GET /api/v1/recipe-instances": { body: [] },
    });
    show(watch, recipeInstance("i9", { zone: "garage", gate: "k1", dataKey: "state" }) as never);
    expect((screen.getByLabelText(/^Gate/) as HTMLSelectElement).value).toBe("k1");
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(api.calls.length).toBeGreaterThan(0));
    expect(api.calls[0].body).toEqual({
      params: { zone: "garage", gate: "k1", dataKey: "state" },
    });
  });

  it("R3: a data-key slot offers the aliases of an equipment of another room", () => {
    show(watch);
    fireEvent.change(screen.getByLabelText(/^Gate/), { target: { value: "k1" } });
    const key = screen.getByLabelText(/Data key/) as HTMLSelectElement;
    expect(Array.from(key.options).map((o) => o.value)).toEqual(["", "state"]);
  });
});
