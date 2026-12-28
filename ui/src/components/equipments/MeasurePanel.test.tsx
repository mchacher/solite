// Sowel's MeasurePanel tests (spec 245), on the box's test helpers: the owner says what a reading
// measures.
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/preact";
import { afterEach, describe, expect, it, vi } from "vitest";
import { dataBinding, equipment, mockApi, resetStores } from "../../test-utils";
import type { DataBindingWithValue, DataCategory, EquipmentType } from "../../types";
import { measureBindings } from "./measure";
import { MeasurePanel } from "./MeasurePanel";

afterEach(() => {
  cleanup();
  resetStores();
  vi.unstubAllGlobals();
});

const reading = (category: DataCategory, defaultCategory?: DataCategory): DataBindingWithValue =>
  dataBinding(category, category, 20, defaultCategory ? { defaultCategory } : {});

const sensor = (type: EquipmentType, ...dataBindings: DataBindingWithValue[]) =>
  equipment("eq", "Probe", type, "garage", { dataBindings });

const asked = (type: EquipmentType, ...bindings: DataBindingWithValue[]) =>
  measureBindings(sensor(type, ...bindings)).map((b) => b.category);

describe("measureBindings", () => {
  it("asks about the temperatures and humidities a device cannot place, temperatures first", () => {
    expect(asked("sensor", reading("humidity"), reading("temperature"), reading("motion"))).toEqual(
      ["temperature", "humidity"],
    );
  });

  it("asks nothing about an outdoor probe or a chip, unless the owner said so", () => {
    expect(asked("thermostat", reading("temperature_outdoor"), reading("temperature"))).toEqual([
      "temperature",
    ]);
    expect(asked("sensor", reading("temperature_device"))).toEqual([]);
    expect(asked("sensor", reading("temperature_device", "temperature"))).toEqual([
      "temperature_device",
    ]);
  });

  it("asks on any type for a reading that counts, never on a weather station", () => {
    expect(asked("switch", reading("temperature"))).toEqual(["temperature"]);
    expect(asked("water_heater", reading("temperature_water"))).toEqual([]);
    expect(asked("weather", reading("temperature"), reading("humidity"))).toEqual([]);
  });
});

describe("MeasurePanel", () => {
  it("renders nothing without a reading to place", () => {
    const { container } = render(
      <MeasurePanel equipment={sensor("sensor", reading("motion"))} onUpdated={vi.fn()} />,
    );
    expect(container.innerHTML).toBe("");
  });

  it("offers the choices of its kind, sends the pick and says when it is refused", async () => {
    const url = "PATCH /api/v1/equipments/eq/data-bindings/db-humidity";
    const api = mockApi({
      [url]: [{ status: 204 }, { status: 400, body: { error: "cannot be" } }],
    });
    const onUpdated = vi.fn();
    render(
      <MeasurePanel equipment={sensor("sensor", reading("humidity"))} onUpdated={onUpdated} />,
    );
    fireEvent.click(screen.getByRole("button"));
    const select = screen.getByRole("combobox") as HTMLSelectElement;
    expect(Array.from(select.options).map((o) => o.value)).toEqual([
      "humidity",
      "humidity_outdoor",
      "humidity_soil",
      "humidity_other",
    ]);
    fireEvent.change(select, { target: { value: "humidity_other" } });
    await waitFor(() => expect(onUpdated).toHaveBeenCalledOnce());
    expect(api.calls).toEqual([{ key: url, body: { category: "humidity_other" } }]);

    fireEvent.change(select, { target: { value: "humidity_soil" } });
    await screen.findByText("cannot be");
    expect(onUpdated).toHaveBeenCalledOnce();
  });
});
