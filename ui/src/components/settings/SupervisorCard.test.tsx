import { cleanup, render, screen } from "@testing-library/preact";
import { afterEach, describe, expect, it, vi } from "vitest";
import { mockApi, resetStores } from "../../test-utils";
import { SupervisorCard } from "./SupervisorCard";

const SUPERVISOR = "GET /api/v1/system/supervisor";

afterEach(() => {
  cleanup();
  resetStores();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

describe("SupervisorCard", () => {
  it("shows a box that started normally", async () => {
    mockApi({
      [SUPERVISOR]: {
        body: {
          mode: "normal",
          bootCause: "power-on",
          lastIncident: null,
          restartsLastHour: 0,
          restartsLastDay: 0,
        },
      },
    });
    render(<SupervisorCard />);
    expect((await screen.findByTestId("supervisor-mode")).textContent).toBe("Normal");
    expect(screen.getByTestId("supervisor-boot").textContent).toBe("Power on");
    expect(screen.getByTestId("supervisor-incident").textContent).toBe("None");
    expect(screen.getByTestId("supervisor-restarts").textContent).toBe(
      "0 in the last hour, 0 in the last day",
    );
    expect(screen.queryByTestId("supervisor-safe")).toBeNull();
  });

  it("warns in safe mode and names the last incident, and an unknown reason is shown as it is", async () => {
    mockApi({
      [SUPERVISOR]: {
        body: {
          mode: "safe",
          bootCause: "watchdog",
          lastIncident: "a-new-reason",
          restartsLastHour: 3,
          restartsLastDay: 4,
        },
      },
    });
    render(<SupervisorCard />);
    expect((await screen.findByTestId("supervisor-mode")).textContent).toContain("Safe mode");
    expect(screen.getByTestId("supervisor-boot").textContent).toBe("The watchdog restarted it");
    expect(screen.getByTestId("supervisor-incident").textContent).toBe("a-new-reason");
    expect(screen.getByTestId("supervisor-restarts").textContent).toContain("3 in the last hour");
    expect(screen.getByTestId("supervisor-safe")).toBeTruthy();
  });

  it("shows the error when the status cannot be read", async () => {
    mockApi({ [SUPERVISOR]: { status: 500, body: { error: "Internal error" } } });
    render(<SupervisorCard />);
    expect(
      await screen.findByText("The server could not handle the request. Try again in a moment."),
    ).toBeTruthy();
    expect(screen.queryByTestId("supervisor-mode")).toBeNull();
  });
});
