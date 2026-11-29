import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/preact";
import { afterEach, describe, expect, it, vi } from "vitest";
import { mockApi, resetStores, type Route } from "../../test-utils";
import { useUpdateEvents } from "../../store/useUpdateEvents";
import { RestartCard } from "./RestartCard";

const RESTART = "POST /api/v1/system/restart";

afterEach(() => {
  cleanup();
  resetStores();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

function box(routes: Record<string, Route | Route[]> = {}) {
  return mockApi({
    [RESTART]: { status: 200, body: { success: true, message: "Restarting" } },
    ...routes,
  });
}

const restartButton = () => screen.getByRole("button", { name: "Restart" }) as HTMLButtonElement;
const confirm = () =>
  fireEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Restart" }));

describe("RestartCard", () => {
  it("is titled Restart and holds the Restart button only (the Factory reset is the Backup page's)", () => {
    box();
    render(<RestartCard />);
    expect(screen.getByRole("heading", { level: 2, name: "Restart" })).toBeTruthy();
    expect(restartButton()).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Factory reset" })).toBeNull();
  });

  it("Cancel sends nothing", () => {
    const api = box();
    render(<RestartCard />);
    fireEvent.click(restartButton());
    expect(screen.getByText("Restart the box? It is back in about a minute.")).toBeTruthy();
    fireEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Cancel" }));
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(api.calls).toEqual([]);
    expect(useUpdateEvents.getState().inProgress).toBe(false);
  });

  it("a 200 opens the overlay with the restart title", async () => {
    const api = box();
    render(<RestartCard />);
    fireEvent.click(restartButton());
    confirm();
    await waitFor(() => expect(useUpdateEvents.getState().inProgress).toBe(true));
    expect(useUpdateEvents.getState().operation).toBe("restart");
    expect(api.count(RESTART)).toBe(1);
  });

  it.each([
    [409, "An update is in progress"],
    [501, "Restart is not available here"],
  ])("a %i shows the server's text, no overlay, the button back", async (status, text) => {
    box({ [RESTART]: { status, body: { error: text } } });
    render(<RestartCard />);
    fireEvent.click(restartButton());
    confirm();
    expect(await screen.findByText(text)).toBeTruthy();
    expect(useUpdateEvents.getState().inProgress).toBe(false);
    expect(restartButton().disabled).toBe(false);
  });
});
