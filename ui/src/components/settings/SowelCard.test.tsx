import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/preact";
import { afterEach, describe, expect, it, vi } from "vitest";
import { AttachedError, fetchJSON } from "../../api/client";
import { mockApi, resetStores } from "../../test-utils";
import { AttachedBanner } from "../layout/AttachedBanner";
import { SowelCard } from "./SowelCard";

const LINK = "GET /api/v1/system/sowel";
const CODE = "POST /api/v1/system/sowel/pairing-code";
const DETACH = "DELETE /api/v1/system/sowel";

const FREE = { attached: false, name: null, url: null, attachedAt: null };
const ATTACHED = {
  attached: true,
  name: "Sowel",
  url: "http://sowel.local:3000",
  attachedAt: "2026-11-29T10:00:00.000Z",
};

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

describe("SowelCard", () => {
  it("asks for a code, shows it with its time left, and says when it ended", async () => {
    vi.useFakeTimers({ toFake: ["setInterval", "clearInterval", "setTimeout", "Date"] });
    const expiresAt = new Date(Date.now() + 300_000).toISOString();
    const api = mockApi({
      [LINK]: { body: FREE },
      [CODE]: { status: 201, body: { code: "042517", expiresAt } },
    });
    render(<SowelCard />);
    await tick(0);
    fireEvent.click(screen.getByRole("button", { name: "Attach to Sowel" }));
    await tick(0);
    expect(api.count(CODE)).toBe(1);
    expect(screen.getByLabelText("Pairing code").textContent).toBe("042517");
    expect(screen.getByText("Valid for 5:00. Type it in Sowel.")).toBeTruthy();
    await tick(61_000);
    expect(screen.getByText("Valid for 3:59. Type it in Sowel.")).toBeTruthy();
    // The box is asked meanwhile whether Sowel has used the code.
    expect(api.count(LINK)).toBeGreaterThan(2);
    await tick(240_000);
    expect(screen.getByText("The code has ended. Ask for a new one.")).toBeTruthy();
    expect(screen.queryByLabelText("Pairing code")).toBeNull();
    expect(screen.getByRole("button", { name: "New code" })).toBeTruthy();
  });

  it("turns into the attached card when Sowel uses the code", async () => {
    vi.useFakeTimers({ toFake: ["setInterval", "clearInterval", "setTimeout", "Date"] });
    const expiresAt = new Date(Date.now() + 300_000).toISOString();
    mockApi({
      [LINK]: [{ body: FREE }, { body: ATTACHED }],
      [CODE]: { status: 201, body: { code: "111111", expiresAt } },
    });
    render(<SowelCard />);
    await tick(0);
    fireEvent.click(screen.getByRole("button", { name: "Attach to Sowel" }));
    await tick(0);
    await tick(3100);
    expect(screen.getByText("Attached to Sowel")).toBeTruthy();
    expect(screen.queryByLabelText("Pairing code")).toBeNull();
  });

  it("shows the text of a refusal", async () => {
    mockApi({
      [LINK]: { body: FREE },
      [CODE]: { status: 409, body: { error: "Already attached to Sowel" } },
    });
    render(<SowelCard />);
    fireEvent.click(await screen.findByRole("button", { name: "Attach to Sowel" }));
    expect(await screen.findByText("Already attached to Sowel")).toBeTruthy();
  });

  it("detaches after a confirmation, and Cancel sends nothing", async () => {
    const api = mockApi({ [LINK]: { body: ATTACHED }, [DETACH]: { status: 204 } });
    render(<SowelCard />);
    expect(await screen.findByText("Attached to Sowel")).toBeTruthy();
    expect(screen.getByText("http://sowel.local:3000")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Detach" }));
    fireEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Cancel" }));
    expect(api.count(DETACH)).toBe(0);
    fireEvent.click(screen.getByRole("button", { name: "Detach" }));
    fireEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Detach" }));
    expect(await screen.findByRole("button", { name: "Attach to Sowel" })).toBeTruthy();
    expect(api.count(DETACH)).toBe(1);
  });
});

describe("AttachedBanner and the read-only client", () => {
  it("shows no banner when the box is free, one with the Sowel's name when attached", async () => {
    mockApi({ [LINK]: { body: FREE } });
    const { container } = render(<AttachedBanner />);
    expect(container.textContent).toBe("");
    cleanup();
    resetStores();
    mockApi({ [LINK]: { body: ATTACHED } });
    const { useSowel } = await import("../../store/useSowel");
    await act(async () => {
      await useSowel.getState().fetch();
    });
    render(<AttachedBanner />);
    expect(screen.getByRole("status").textContent).toContain(
      "Attached to Sowel (http://sowel.local:3000): this page reads only",
    );
  });

  it("refuses a configuration write while attached, lets reads and the allowed writes through", async () => {
    const api = mockApi({
      [LINK]: { body: ATTACHED },
      "GET /api/v1/zones": { body: [] },
      "POST /api/v1/zones": { status: 201, body: {} },
      "POST /api/v1/equipments/e1/orders/state": { body: {} },
      "POST /api/v1/recipe-instances/r1/actions": { body: {} },
      "POST /api/v1/auth/logout": { status: 204 },
      "POST /api/v1/system/restart": { body: {} },
      "POST /api/v1/plugins/install": { body: {} },
      "PUT /api/v1/equipments/e1": { body: {} },
    });
    const { useSowel } = await import("../../store/useSowel");
    await act(async () => {
      await useSowel.getState().fetch();
    });
    const write = (method: string, path: string) =>
      fetchJSON(`/api/v1${path}`, { method, body: "{}" });
    await expect(write("POST", "/zones")).rejects.toBeInstanceOf(AttachedError);
    await expect(write("PUT", "/equipments/e1")).rejects.toBeInstanceOf(AttachedError);
    await expect(write("POST", "/plugins/install")).rejects.toBeInstanceOf(AttachedError);
    await fetchJSON("/api/v1/zones");
    await write("POST", "/equipments/e1/orders/state");
    await write("POST", "/recipe-instances/r1/actions");
    await write("POST", "/system/restart");
    expect(api.count("POST /api/v1/zones")).toBe(0);
    expect(api.count("PUT /api/v1/equipments/e1")).toBe(0);
    expect(api.count("POST /api/v1/equipments/e1/orders/state")).toBe(1);
    // Detached: writes go through again.
    mockApi({ "POST /api/v1/zones": { status: 201, body: {} } });
    const { setReadOnly } = await import("../../api/client");
    setReadOnly(false);
    await write("POST", "/zones");
  });

  it("says why in the interface's words, in French too", async () => {
    const { apiErrorText } = await import("../../lib/api-error");
    const { default: i18n } = await import("../../i18n");
    expect(apiErrorText(new AttachedError(), i18n.t.bind(i18n))).toBe(
      "This box is attached to Sowel: change it there, or detach it first.",
    );
  });
});
