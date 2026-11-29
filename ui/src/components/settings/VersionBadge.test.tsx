import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/preact";
import { afterEach, describe, expect, it, vi } from "vitest";
import { mockApi, resetStores, type Route } from "../../test-utils";
import { useUpdateEvents } from "../../store/useUpdateEvents";
import { UpdateOverlay } from "../system/UpdateOverlay";
import { VersionBadge } from "./VersionBadge";

const VERSION = "GET /api/v1/system/version";
const CHECK = "POST /api/v1/system/version/check";
const UPDATE = "POST /api/v1/system/update";
const HEALTH = "GET /api/v1/health";

const RUNNING = { current: "0.10.0", latest: null, updateAvailable: false, releaseUrl: null };
const AVAILABLE = {
  current: "0.10.0",
  latest: "0.11.0",
  updateAvailable: true,
  releaseUrl: "https://example.test/releases/v0.11.0",
};
// A release whose `minVersion` is above the running one: the box says it is not available.
const BLOCKED = { ...AVAILABLE, latest: "0.12.0", updateAvailable: false };

afterEach(() => {
  vi.useRealTimers();
  cleanup();
  resetStores();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

/** The badge and the overlay under it, as the page and the root hold them. */
async function show(routes: Record<string, Route | Route[]>) {
  const api = mockApi({
    [HEALTH]: { body: { status: "ok", uptime: { ms: 3 * 86_400_000, human: "3d" } } },
    ...routes,
  });
  render(
    <>
      <VersionBadge />
      <UpdateOverlay />
    </>,
  );
  return api;
}

const openDialog = async () => {
  fireEvent.click(await screen.findByRole("button", { name: "v0.11.0" }));
  return screen.getByRole("dialog");
};
const confirmUpdate = (dialog: HTMLElement) =>
  fireEvent.click(within(dialog).getByRole("button", { name: "Update" }));

describe("VersionBadge (spec 068, R2.1)", () => {
  it("shows the running version and the check button, no red button", async () => {
    await show({ [VERSION]: { body: RUNNING } });
    expect(await screen.findByText("v0.10.0")).toBeTruthy();
    expect(screen.getByRole("button", { name: "Check for updates" })).toBeTruthy();
    expect(screen.queryByRole("button", { name: /^v0\.1[1-9]/ })).toBeNull();
  });

  it("shows nothing when the version cannot be read", async () => {
    const api = await show({ [VERSION]: { status: 500, body: { error: "Busy" } } });
    await waitFor(() => expect(api.count(VERSION)).toBe(1));
    await new Promise((resolve) => setTimeout(resolve, 30));
    expect(screen.queryByText(/^v\d/)).toBeNull();
    expect(screen.queryByRole("button", { name: "Check for updates" })).toBeNull();
  });

  it("shows the red button of the new version, which opens the confirmation with the notes link", async () => {
    await show({ [VERSION]: { body: AVAILABLE } });
    const dialog = await openDialog();
    expect(
      within(dialog).getByText(/The box downloads and installs version 0\.11\.0/),
    ).toBeTruthy();
    const notes = within(dialog).getByRole("link", { name: /Release notes/ });
    expect(notes.getAttribute("href")).toBe("https://example.test/releases/v0.11.0");
    expect(notes.getAttribute("target")).toBe("_blank");
    // Cancel sends nothing.
    fireEvent.click(within(dialog).getByRole("button", { name: "Cancel" }));
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(useUpdateEvents.getState().inProgress).toBe(false);
  });

  it("leaves the notes link out when the release has no address", async () => {
    await show({ [VERSION]: { body: { ...AVAILABLE, releaseUrl: "" } } });
    const dialog = await openDialog();
    expect(within(dialog).queryByRole("link")).toBeNull();
  });

  it("shows no red button when the release's minVersion is above the running one, and says why", async () => {
    await show({ [VERSION]: { body: BLOCKED } });
    await screen.findByText("v0.10.0");
    expect(screen.queryByRole("button", { name: "v0.12.0" })).toBeNull();
    const why = await screen.findByTestId("update-blocked");
    expect(why.getAttribute("title")).toBe(
      "This version cannot be installed directly from this one: see its release notes",
    );
    expect(within(why).getByRole("link").getAttribute("href")).toBe(AVAILABLE.releaseUrl);
  });
});

describe("VersionBadge, while the version is not known", () => {
  it("shows a spinner while the version is read, never an empty card", async () => {
    let answer: () => void = () => {};
    const pending = new Promise<void>((resolve) => (answer = resolve));
    await show({
      [VERSION]: async () => {
        await pending;
        return { body: RUNNING };
      },
    });
    expect(screen.getByRole("status", { name: "Loading..." })).toBeTruthy();
    answer();
    expect(await screen.findByText("v0.10.0")).toBeTruthy();
    expect(screen.queryByRole("status", { name: "Loading..." })).toBeNull();
  });

  it("says why when the version cannot be read", async () => {
    await show({ [VERSION]: { status: 500, body: { error: "Boom" } } });
    const alert = await screen.findByRole("alert");
    expect(alert.textContent).toContain("Could not read the version:");
    expect(screen.queryByRole("status", { name: "Loading..." })).toBeNull();
  });
});

describe("VersionBadge, the check", () => {
  const check = async () =>
    fireEvent.click(await screen.findByRole("button", { name: "Check for updates" }));

  it("posts the check, then shows the new release", async () => {
    const api = await show({ [VERSION]: { body: RUNNING }, [CHECK]: { body: AVAILABLE } });
    await check();
    expect(await screen.findByRole("button", { name: "v0.11.0" })).toBeTruthy();
    expect(api.count(CHECK)).toBe(1);
  });

  it("says Up to date for 5 s when nothing newer is found", async () => {
    await show({
      [VERSION]: { body: RUNNING },
      [CHECK]: { body: { ...RUNNING, latest: "0.10.0" } },
    });
    const button = await screen.findByRole("button", { name: "Check for updates" });
    vi.useFakeTimers();
    fireEvent.click(button);
    await act(async () => {
      await vi.advanceTimersByTimeAsync(10);
    });
    expect(screen.getByText("Up to date")).toBeTruthy();
    await act(async () => {
      await vi.advanceTimersByTimeAsync(4800);
    });
    expect(screen.getByText("Up to date")).toBeTruthy();
    await act(async () => {
      await vi.advanceTimersByTimeAsync(300);
    });
    expect(screen.queryByText("Up to date")).toBeNull();
  });

  it("shows the server's text when the check is refused (429)", async () => {
    await show({
      [VERSION]: { body: RUNNING },
      [CHECK]: { status: 429, body: { error: "Please wait 12s before checking again" } },
    });
    await check();
    expect(await screen.findByText("Please wait 12s before checking again")).toBeTruthy();
  });
});

describe("VersionBadge, the update (spec 068, R2.4)", () => {
  it("opens the overlay at the click, before the request answers", async () => {
    let release: () => void = () => {};
    const gate = new Promise<void>((resolve) => (release = resolve));
    await show({
      [VERSION]: { body: AVAILABLE },
      [UPDATE]: async () => {
        await gate;
        return { body: { message: "Installed 0.11.0, restarting" } };
      },
    });
    confirmUpdate(await openDialog());
    expect(await screen.findByText("Update in progress")).toBeTruthy();
    expect(screen.queryByRole("dialog")).toBeNull();
    release();
  });

  it("keeps the overlay after the 200", async () => {
    const api = await show({
      [VERSION]: { body: AVAILABLE },
      [UPDATE]: { body: { message: "Installed 0.11.0, restarting" } },
    });
    confirmUpdate(await openDialog());
    await waitFor(() => expect(api.count(UPDATE)).toBe(1));
    expect(await screen.findByText("Update in progress")).toBeTruthy();
    expect(api.calls.find((c) => c.key === UPDATE)!.body).toBeUndefined();
  });

  it.each([
    [400, "No update available"],
    [409, "The running image is not confirmed yet"],
    [413, "Update file too large"],
    [429, "Please wait before trying again"],
    [503, "The clock is not set yet: try again later"],
  ])(
    "a %i closes the overlay and opens the dialog again with the server's text",
    async (status, text) => {
      await show({ [VERSION]: { body: AVAILABLE }, [UPDATE]: { status, body: { error: text } } });
      confirmUpdate(await openDialog());
      const dialog = await screen.findByRole("dialog");
      expect(within(dialog).getByText(text)).toBeTruthy();
      expect(screen.queryByText("Update in progress")).toBeNull();
      expect(useUpdateEvents.getState().inProgress).toBe(false);
    },
  );

  it("a 500 after the overlay opened shows the failed overlay with the text", async () => {
    await show({
      [VERSION]: { body: AVAILABLE },
      [UPDATE]: { status: 500, body: { error: "Download failed: connection reset" } },
    });
    confirmUpdate(await openDialog());
    expect(await screen.findByText("Update failed")).toBeTruthy();
    expect(screen.getByText("Download failed: connection reset")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Close" }));
    expect(screen.queryByText("Update failed")).toBeNull();
  });

  it("a network error keeps the overlay, whose polling decides", async () => {
    await show({
      [VERSION]: { body: AVAILABLE },
      [UPDATE]: () => {
        throw new TypeError("Failed to fetch");
      },
    });
    confirmUpdate(await openDialog());
    await waitFor(() => expect(useUpdateEvents.getState().inProgress).toBe(true));
    await new Promise((resolve) => setTimeout(resolve, 30));
    expect(screen.getByText("Update in progress")).toBeTruthy();
    expect(screen.queryByRole("dialog")).toBeNull();
  });
});
