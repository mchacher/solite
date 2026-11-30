import { act, cleanup, fireEvent, render, screen } from "@testing-library/preact";
import { afterEach, describe, expect, it, vi } from "vitest";
import { App } from "../../App";
import { asStandardUser, authTokens, mockApi, resetStores, type Route } from "../../test-utils";
import { useAuth } from "../../store/useAuth";
import { useLive } from "../../store/useLive";
import { useUpdateEvents } from "../../store/useUpdateEvents";
import { UpdateOverlay } from "./UpdateOverlay";

const HEALTH = "GET /api/v1/health";
const DAY = 24 * 60 * 60 * 1000;

afterEach(() => {
  vi.useRealTimers();
  cleanup();
  resetStores();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

const tick = (ms: number) =>
  act(async () => {
    await vi.advanceTimersByTimeAsync(ms);
  });

/** The box under the overlay: `bootAt` is when the answering process started. */
function box(bootAt: () => number | "down", extra: Record<string, Route> = {}) {
  return mockApi({
    [HEALTH]: () => {
      const boot = bootAt();
      if (boot === "down") throw new TypeError("Failed to fetch");
      return { body: { status: "ok", uptime: { ms: Date.now() - boot, human: "x" } } };
    },
    ...extra,
  });
}

/** The overlay open on a running update, with fake timers. */
function open(reload = vi.fn()) {
  vi.useFakeTimers();
  useUpdateEvents.setState({
    inProgress: true,
    version: { current: "0.10.0", latest: "0.11.0", updateAvailable: true, releaseUrl: null },
  });
  render(<UpdateOverlay reload={reload} />);
  return reload;
}

describe("UpdateOverlay, the swap (spec 068, R2.5)", () => {
  it("shows the title and the text while an update is in progress, nothing otherwise", () => {
    box(() => 0);
    render(<UpdateOverlay />);
    expect(screen.queryByText("Update in progress")).toBeNull();
    act(() => useUpdateEvents.setState({ inProgress: true }));
    expect(screen.getByText("Update in progress")).toBeTruthy();
    expect(
      screen.getByText("Solite is updating. The page will reload automatically in a few moments."),
    ).toBeTruthy();
  });

  it("reloads when the health answers a later boot", async () => {
    const start = Date.now();
    let boot = start - 3 * DAY;
    box(() => boot);
    const reload = open();
    await tick(0);
    expect(reload).not.toHaveBeenCalled();
    // The box restarts: the next answer comes from a process started after the first.
    await tick(9000);
    boot = Date.now() - 4000;
    await tick(3000);
    expect(reload).toHaveBeenCalled();
  });

  it("does not reload when the health answers the same process", async () => {
    const boot = Date.now() - 3 * DAY;
    const api = box(() => boot);
    const reload = open();
    await tick(30_000);
    expect(api.count(HEALTH)).toBeGreaterThan(5);
    expect(reload).not.toHaveBeenCalled();
  });

  it("keeps polling when the health fails, and does not reload", async () => {
    const api = box(() => "down");
    const reload = open();
    await tick(15_000);
    expect(api.count(HEALTH)).toBeGreaterThanOrEqual(5);
    expect(reload).not.toHaveBeenCalled();
  });

  it("shows the Reload now button after 3 minutes, the polling going on", async () => {
    const boot = Date.now() - 3 * DAY;
    const api = box(() => boot);
    const reload = open();
    await tick(179_000);
    expect(screen.queryByRole("button", { name: "Reload now" })).toBeNull();
    await tick(2000);
    const button = screen.getByRole("button", { name: "Reload now" });
    const before = api.count(HEALTH);
    await tick(6000);
    expect(api.count(HEALTH)).toBeGreaterThan(before);
    fireEvent.click(button);
    expect(reload).toHaveBeenCalledTimes(1);
  });

  it("never runs two polls at once, and ends a poll that hangs after 5 s", async () => {
    let calls = 0;
    vi.stubGlobal(
      "fetch",
      vi.fn((_url: string, init?: RequestInit) => {
        calls += 1;
        return new Promise((_resolve, reject) => {
          init?.signal?.addEventListener("abort", () =>
            reject(new DOMException("aborted", "AbortError")),
          );
        });
      }),
    );
    open();
    await tick(0);
    expect(calls).toBe(1);
    // 3 s, 4.9 s: the first poll still hangs, no second one.
    await tick(3000);
    await tick(1900);
    expect(calls).toBe(1);
    // 5 s: the first is ended; the next interval (6 s) starts the second.
    await tick(1200);
    expect(calls).toBe(2);
  });

  it("polls once more when the live stream reconnects, not twice", async () => {
    const boot = Date.now() - 3 * DAY;
    const api = box(() => boot);
    useLive.setState({ status: "closed" });
    open();
    await tick(0);
    const before = api.count(HEALTH);
    act(() => useLive.setState({ status: "open" }));
    await tick(0);
    expect(api.count(HEALTH)).toBe(before + 1);
  });

  it("shows the box's last progress message, also when this browser did not start the update", async () => {
    box(() => 0);
    render(<UpdateOverlay />);
    expect(screen.queryByText("Update in progress")).toBeNull();
    // Another browser's update: the live stream sets the progress and the state.
    act(() => useUpdateEvents.setState({ inProgress: true, progress: "Writing the update: 30 %" }));
    expect(screen.getByText("Update in progress")).toBeTruthy();
    expect(screen.getByText("Writing the update: 30 %")).toBeTruthy();
  });

  it("titles a restart Restarting", () => {
    box(() => 0);
    render(<UpdateOverlay />);
    act(() => useUpdateEvents.getState().begin("restart"));
    expect(screen.getByText("Restarting")).toBeTruthy();
    expect(
      screen.getByText("The box is restarting. The page will reload by itself in a few moments."),
    ).toBeTruthy();
  });

  it("shows above the login screen, with no session", async () => {
    mockApi({
      "GET /api/v1/auth/status": { body: { setupRequired: false } },
      [HEALTH]: { body: { status: "ok", uptime: { ms: 1000, human: "1s" } } },
    });
    useUpdateEvents.setState({ inProgress: true });
    render(<App />);
    // The login screen is there (once the status is read) and the overlay is over it.
    expect(await screen.findByLabelText("Password")).toBeTruthy();
    expect(screen.getByText("Update in progress")).toBeTruthy();
  });
});

describe("UpdateOverlay, the failure (spec 068, R2.7)", () => {
  it("shows the failed overlay with the text and the hint; Close clears the failure and the state", () => {
    box(() => 0);
    useAuth.setState({ user: authTokens().user });
    render(<UpdateOverlay />);
    act(() => {
      useUpdateEvents.setState({ inProgress: true });
      useUpdateEvents.getState().setFailure({ message: "Truncated update", operation: "update" });
    });
    expect(screen.getByText("Update failed")).toBeTruthy();
    expect(screen.getByText("Truncated update")).toBeTruthy();
    expect(
      screen.getByText("Solite still runs the previous version; nothing was installed."),
    ).toBeTruthy();
    expect(screen.queryByText("Update in progress")).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Close" }));
    expect(screen.queryByText("Update failed")).toBeNull();
    expect(useUpdateEvents.getState().failure).toBeNull();
    expect(useUpdateEvents.getState().inProgress).toBe(false);
  });

  it("shows a standard user the outcome but not the reason", () => {
    box(() => 0);
    asStandardUser();
    render(<UpdateOverlay />);
    act(() => {
      useUpdateEvents.getState().setFailure({ message: "Truncated update", operation: "update" });
    });
    expect(screen.getByText("Update failed")).toBeTruthy();
    expect(screen.queryByText("Truncated update")).toBeNull();
    expect(
      screen.getByText("Solite still runs the previous version; nothing was installed."),
    ).toBeTruthy();
  });
});
