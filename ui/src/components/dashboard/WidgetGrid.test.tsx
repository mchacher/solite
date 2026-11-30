// The grid and its edit mode (spec 075): delete, rename, a drop, and the pickers' overlay (#538).
import { cleanup, fireEvent, render, screen } from "@testing-library/preact";
import { afterEach, describe, expect, it, vi } from "vitest";
import { mockApi, resetStores, zone } from "../../test-utils";
import { equipmentWidget, light } from "./tile-fixtures";
import { WidgetGrid } from "./WidgetGrid";
import { PickerOverlay } from "./DashboardEditor";

// dnd-kit cannot measure a layout in jsdom: its context hands the test the drop handler.
let drop: ((event: { active: { id: string }; over: { id: string } | null }) => void) | null = null;
vi.mock("@dnd-kit/core", async (original) => {
  const actual = await original<typeof import("@dnd-kit/core")>();
  return {
    ...actual,
    DndContext: ({ children, onDragEnd }: { children: unknown; onDragEnd: typeof drop }) => {
      drop = onDragEnd;
      return children;
    },
  };
});

afterEach(() => {
  cleanup();
  resetStores();
  vi.unstubAllGlobals();
});

const lamps = [light("l1", "Lamp one", "z", false), light("l2", "Lamp two", "z", true)];
const widgets = [equipmentWidget("w1", "l1"), equipmentWidget("w2", "l2")];

function edit(
  props: {
    onReorder?: () => void;
    onDelete?: () => void;
    onWrite?: (write: () => Promise<unknown>) => Promise<void>;
  } = {},
) {
  render(
    <WidgetGrid
      widgets={widgets}
      equipmentMap={new Map(lamps.map((e) => [e.id, e]))}
      zoneMap={new Map([["z", zone("z", "Room")]])}
      zoneLabels={new Map()}
      equipmentZones={new Map()}
      equipments={lamps}
      editMode
      onExecuteOrder={vi.fn()}
      onReorder={props.onReorder ?? vi.fn()}
      onDelete={props.onDelete ?? vi.fn()}
      onWrite={props.onWrite ?? (async (write) => void (await write()))}
    />,
  );
}

describe("the grid in edit mode (lazy chunk)", () => {
  it("deletes a tile", async () => {
    const onDelete = vi.fn();
    edit({ onDelete });
    await screen.findByText("Lamp one");
    // The first tile's overlay buttons come first in the document: palette, then delete.
    fireEvent.click(document.querySelectorAll("button")[1]);
    expect(onDelete).toHaveBeenCalledWith("w1");
  });

  it("renames a tile: the label goes to the box with a PATCH", async () => {
    const api = mockApi({
      "PATCH /api/v1/dashboard/widgets/w1": { body: { ...widgets[0], label: "Reading" } },
    });
    edit();
    await screen.findByText("Lamp one");
    fireEvent.click(document.querySelector("button.cursor-text")!);
    const field = document.querySelector(
      "input[type='text'], input:not([type])",
    ) as HTMLInputElement;
    expect(field.value).toBe("Lamp one");
    fireEvent.input(field, { target: { value: "Reading" } });
    fireEvent.keyDown(field, { key: "Enter" });
    await vi.waitFor(() => expect(api.count("PATCH /api/v1/dashboard/widgets/w1")).toBe(1));
    expect(api.calls[0].body).toEqual({ label: "Reading" });
  });

  it("a drop sends the whole new order", async () => {
    const onReorder = vi.fn();
    edit({ onReorder });
    await screen.findByText("Lamp one");
    drop!({ active: { id: "w1" }, over: { id: "w2" } });
    expect(onReorder).toHaveBeenCalledWith(["w2", "w1"]);
    onReorder.mockClear();
    drop!({ active: { id: "w1" }, over: null });
    expect(onReorder).not.toHaveBeenCalled();
  });
});

describe("PickerOverlay", () => {
  it("portals the phone's overlay out of the jiggling card, and dismisses on its backdrop", () => {
    const onDismiss = vi.fn();
    render(
      <div data-testid="card" style={{ transform: "rotate(0.7deg)" }}>
        <PickerOverlay mobile onDismiss={onDismiss}>
          <div data-testid="picker">content</div>
        </PickerOverlay>
      </div>,
    );
    expect(screen.getByTestId("card").contains(screen.getByTestId("picker"))).toBe(false);
    (document.querySelector(".fixed.inset-0.bg-black\\/20") as HTMLElement).click();
    expect(onDismiss).toHaveBeenCalledTimes(1);
  });

  it("keeps the desktop popover inline", () => {
    render(
      <div data-testid="card">
        <PickerOverlay mobile={false} onDismiss={() => {}}>
          <div data-testid="picker">content</div>
        </PickerOverlay>
      </div>,
    );
    expect(screen.getByTestId("card").contains(screen.getByTestId("picker"))).toBe(true);
  });
});
