import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/preact";
import { afterEach, describe, expect, it, vi } from "vitest";
import {
  aggregate,
  asStandardUser,
  equipment,
  fixtures,
  light,
  mockApi,
  motionLightRecipe,
  recipeInstance,
  resetStores,
  sensor,
  zone,
} from "../../test-utils";
import { useModes } from "../../store/useModes";
import { useRecipes } from "../../store/useRecipes";
import { useZones } from "../../store/useZones";
import { ZonePage } from "./ZonePage";

afterEach(() => {
  cleanup();
  resetStores();
  vi.unstubAllGlobals();
});

const noOrder = vi.fn(async () => {});
const garage = zone("garage", "Garage", [], "root");

describe("ZonePage", () => {
  it("shows the zone name as h1, the pills of the aggregate and the lights line", () => {
    render(
      <ZonePage
        zone={garage}
        aggregate={aggregate({
          temperature: 12.6,
          humidity: 59,
          luminosity: 320,
          motion: true,
          motionSensors: 1,
          lightsTotal: 2,
          lightsOn: 1,
        })}
        equipments={[]}
        onExecuteOrder={noOrder}
      />,
    );
    expect(screen.getByRole("heading", { level: 1 }).textContent).toBe("Garage");
    // Sowel's units: a thin or no-break space before them, so the text is matched without it.
    const text = (document.body.textContent ?? "").replace(/[\u202f\u00a0]/g, " ");
    expect(text).toContain("12.6°");
    expect(text).toContain("59%");
    expect(text).toContain("320 lx");
    expect(text).toContain("Motion");
    expect(screen.getByText("1/2")).toBeTruthy(); // the lights pill
    expect(screen.getByText("1 light on")).toBeTruthy(); // ZoneHeroLead
  });

  it("says all lights are off, and shows no pill that has no data", () => {
    render(
      <ZonePage
        zone={garage}
        aggregate={aggregate({ lightsTotal: 2, lightsOn: 0 })}
        equipments={[]}
        onExecuteOrder={noOrder}
      />,
    );
    expect(screen.getByText("all lights off")).toBeTruthy();
    expect(screen.queryByText("Motion")).toBeNull();
    expect(screen.queryByText("Calm")).toBeNull();
  });

  it("lists the equipments of the zone by family: lights, then sensors; a disabled one has no control and is not dimmed", () => {
    render(
      <ZonePage
        zone={garage}
        aggregate={aggregate()}
        equipments={[
          sensor("s", "Garage climate", "garage"),
          light("l", "Garage light", "garage", true),
          light("d", "Old light", "garage", false, { enabled: false }),
        ]}
        onExecuteOrder={noOrder}
      />,
    );
    const titles = screen.getAllByText(/^(Lights|Sensors)$/).map((e) => e.textContent);
    expect(titles).toEqual(["Lights", "Sensors"]);
    const names = screen
      .getAllByText(/Garage light|Old light|Garage climate/)
      .map((e) => e.textContent);
    expect(names).toEqual(["Garage light", "Old light", "Garage climate"]);
    // The enabled light has its button; the disabled one has none and is not dimmed.
    const row = (name: string) =>
      screen.getByText(name).closest("div[class*='slice-rows'] > div") as HTMLElement;
    expect(within(row("Old light")).queryByRole("button")).toBeNull();
    expect(row("Old light").querySelector(".opacity-50")).toBeNull();
    expect(within(row("Garage light")).getByRole("button").getAttribute("title")).toBe("Turn off");
    // The sensor's values (Sowel's SensorValues).
    expect((row("Garage climate").textContent ?? "").replace(/[\u202f\u00a0]/g, " ")).toContain(
      "59%",
    );
  });

  it("shows an offline equipment with Sowel's badge", () => {
    render(
      <ZonePage
        zone={garage}
        aggregate={aggregate()}
        equipments={[light("l", "Garage light", "garage", false, { status: "offline" })]}
        onExecuteOrder={noOrder}
      />,
    );
    expect(screen.getByRole("status").textContent).toBe("Disconnected");
  });

  it("gives a light_dimmable with no order its name, icon and an icon-only badge, and no control", () => {
    render(
      <ZonePage
        zone={garage}
        aggregate={aggregate()}
        equipments={[equipment("d", "Dimmer", "light_dimmable", "garage", { status: "degraded" })]}
        onExecuteOrder={noOrder}
      />,
    );
    const row = screen.getByText("Dimmer").closest("div[class*='slice-rows'] > div") as HTMLElement;
    expect(row.querySelector("svg")).toBeTruthy();
    expect(within(row).getByRole("status").getAttribute("aria-label")).toContain("Degraded");
    expect(within(row).queryByRole("button")).toBeNull();
  });

  it("only lists the equipments it is given, and says there is none", () => {
    render(
      <ZonePage zone={garage} aggregate={undefined} equipments={[]} onExecuteOrder={noOrder} />,
    );
    expect(screen.getByText("No equipments")).toBeTruthy();
    expect(
      screen.getByText(
        "Garage has no equipments yet. Add equipments in Administration > Equipments.",
      ),
    ).toBeTruthy();
  });

  it("opens the equipment form with this room chosen from the panel's +", () => {
    mockApi({ "GET /api/v1/devices": { body: [] } });
    useZones.setState({ tree: [zone("root", "Home", [garage])] });
    render(
      <ZonePage
        zone={garage}
        aggregate={undefined}
        equipments={[light("l", "Garage light", "garage", true)]}
        onExecuteOrder={noOrder}
      />,
    );
    expect(screen.queryByRole("dialog")).toBeNull();
    const plus = screen.getByRole("button", { name: "Create equipment" });
    expect(plus.className).toContain("w-8 h-8");
    fireEvent.click(plus);
    expect(screen.getByRole("dialog", { name: "Create equipment" })).toBeTruthy();
    expect((screen.getByLabelText("Zone") as HTMLSelectElement).value).toBe("garage");
  });

  it("an empty room: its message, and Create equipment opens the form", () => {
    mockApi({ "GET /api/v1/devices": { body: [] } });
    useZones.setState({ tree: [zone("root", "Home", [garage])] });
    render(
      <ZonePage zone={garage} aggregate={undefined} equipments={[]} onExecuteOrder={noOrder} />,
    );
    expect(screen.getByText("No equipments")).toBeTruthy();
    // The button of the empty state is the second "Create equipment" (the first is the panel's +).
    const buttons = screen.getAllByRole("button", { name: "Create equipment" });
    expect(buttons).toHaveLength(2);
    fireEvent.click(buttons[1]);
    expect(screen.getByRole("dialog", { name: "Create equipment" })).toBeTruthy();
    expect((screen.getByLabelText("Zone") as HTMLSelectElement).value).toBe("garage");
  });

  it("lays the page out in two columns: Equipments left, Behaviours right", () => {
    const { container } = render(
      <ZonePage
        zone={garage}
        aggregate={aggregate()}
        equipments={[light("l", "Garage light", "garage", true)]}
        onExecuteOrder={noOrder}
      />,
    );
    const grid = container.querySelector(".grid") as HTMLElement;
    expect(grid.className).toContain("grid-cols-1");
    expect(grid.className).toContain("lg:grid-cols-[1.5fr_1fr]");
    expect(grid.className).toContain("max-w-[1200px]");
    const [left, right] = Array.from(grid.children) as HTMLElement[];
    expect(within(left).getByRole("heading", { name: "Equipments" })).toBeTruthy();
    expect(within(left).getByText("Garage light")).toBeTruthy();
    expect(within(right).getByRole("heading", { name: "Behaviors" })).toBeTruthy();
    expect(within(left).queryByRole("heading", { name: "Behaviors" })).toBeNull();
  });

  it("the header: the name from lg, the lead from sm, and no Add equipment button", () => {
    const { container } = render(
      <ZonePage
        zone={garage}
        aggregate={aggregate({ lightsTotal: 2, lightsOn: 1 })}
        equipments={[]}
        onExecuteOrder={noOrder}
      />,
    );
    const header = container.firstElementChild!.firstElementChild as HTMLElement;
    expect(header.className).toContain("hidden sm:block");
    expect(header.querySelector("h1")!.className).toContain("hidden lg:block");
    expect(within(header).getByText("1 light on")).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Add equipment" })).toBeNull();
  });

  it("no room: Sowel's empty state, with a link to the Topology page", () => {
    render(
      <ZonePage
        zone={zone("root", "Home")}
        aggregate={undefined}
        equipments={[]}
        onExecuteOrder={noOrder}
        empty
      />,
    );
    expect(screen.getByText("Welcome to Home")).toBeTruthy();
    expect(
      screen.getByText("Create your first zone in Administration > Home Topology to get started."),
    ).toBeTruthy();
    const link = screen.getByRole("link", { name: "Open the Topology page" });
    expect(link.getAttribute("href")).toBe("#/zones");
  });

  it("keeps Create enabled with no device, from the panel's +", async () => {
    mockApi({ "GET /api/v1/devices": { body: [fixtures.zbminir2()] } });
    useZones.setState({ tree: [zone("root", "Home", [garage])] });
    render(
      <ZonePage zone={garage} aggregate={undefined} equipments={[]} onExecuteOrder={noOrder} />,
    );
    fireEvent.click(screen.getAllByRole("button", { name: "Create equipment" })[0]);
    fireEvent.input(screen.getByLabelText("Name"), { target: { value: "Lumière" } });
    fireEvent.click(screen.getByRole("button", { name: "Next: Select devices" }));
    await waitFor(() => expect(screen.queryByText("Loading devices...")).toBeNull());
    const create = screen.getByRole("button", { name: "Create" }) as HTMLButtonElement;
    expect(create.disabled).toBe(false);
    expect(
      screen.getByText("You can also add devices later from the equipment's page"),
    ).toBeTruthy();
    fireEvent.click(screen.getByLabelText("ZBMINIR2"));
    expect(create.disabled).toBe(false);
  });

  it("shows the Behaviours panel, with its instances when the host has recipes and the store link without", () => {
    useRecipes.setState({ recipesLoaded: true });
    render(
      <ZonePage
        zone={garage}
        aggregate={aggregate()}
        equipments={[light("l", "Garage light", "garage", true)]}
        onExecuteOrder={noOrder}
      />,
    );
    expect(screen.getByText("No recipe is installed")).toBeTruthy();
    expect(screen.queryByText("Motion Light")).toBeNull();
    cleanup();
    useRecipes.setState({
      recipes: [motionLightRecipe()],
      instances: [recipeInstance("i1", { zone: "garage", lights: ["l"] })],
    });
    render(
      <ZonePage
        zone={garage}
        aggregate={aggregate()}
        equipments={[light("l", "Garage light", "garage", true)]}
        onExecuteOrder={noOrder}
      />,
    );
    expect(screen.getByRole("heading", { name: "Behaviors" })).toBeTruthy();
    expect(screen.getByText("Recipes")).toBeTruthy();
    expect(screen.getByText("Motion Light")).toBeTruthy();
  });

  describe("a standard user (spec 077)", () => {
    it("has no + in the Equipments panel and no Create equipment in an empty room", () => {
      asStandardUser();
      render(
        <ZonePage zone={garage} aggregate={undefined} equipments={[]} onExecuteOrder={noOrder} />,
      );
      expect(screen.queryByRole("button", { name: "Create equipment" })).toBeNull();
      cleanup();
      render(
        <ZonePage
          zone={garage}
          aggregate={undefined}
          equipments={[light("l", "Garage light", "garage", true)]}
          onExecuteOrder={noOrder}
        />,
      );
      expect(screen.queryByRole("button", { name: "Create equipment" })).toBeNull();
    });

    it("has no Modes slice, no recipe +, no Add a recipe, no recipe Settings or switch", () => {
      asStandardUser();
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
      useRecipes.setState({
        recipes: [motionLightRecipe()],
        recipesLoaded: true,
        instances: [recipeInstance("i1", { zone: "garage", lights: ["l"] })],
      });
      render(
        <ZonePage
          zone={garage}
          aggregate={aggregate()}
          equipments={[light("l", "Garage light", "garage", true)]}
          onExecuteOrder={noOrder}
        />,
      );
      expect(screen.getByText("Motion Light")).toBeTruthy();
      expect(screen.queryByText("Modes")).toBeNull();
      expect(screen.queryByText("Night")).toBeNull();
      expect(screen.queryByRole("button", { name: "Add a recipe" })).toBeNull();
      expect(screen.queryByRole("switch")).toBeNull();
      expect(screen.queryByRole("button", { name: "Settings" })).toBeNull();
    });

    it("keeps the Global commands and the equipments' controls, and sends the orders", async () => {
      asStandardUser();
      const api = mockApi({ "POST /api/v1/zones/garage/orders/allLightsOff": { body: {} } });
      const order = vi.fn(async () => {});
      render(
        <ZonePage
          zone={garage}
          aggregate={aggregate({ lightsTotal: 1, lightsOn: 1 })}
          equipments={[light("l", "Garage light", "garage", true)]}
          onExecuteOrder={order}
        />,
      );
      fireEvent.click(screen.getByRole("button", { name: "All lights off" }));
      await waitFor(() =>
        expect(api.count("POST /api/v1/zones/garage/orders/allLightsOff")).toBe(1),
      );
      fireEvent.click(screen.getByTitle("Turn off"));
      await waitFor(() => expect(order).toHaveBeenCalledWith("l", "state", "OFF"));
    });
  });
});
