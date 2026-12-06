import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/preact";
import { afterEach, describe, expect, it, vi } from "vitest";
import { mockApi, resetStores, storeSession, type Route } from "../../test-utils";
import { useAuth } from "../../store/useAuth";
import { BackupPage } from "./BackupPage";

afterEach(async () => {
  cleanup();
  resetStores();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
  await new Promise((resolve) => setTimeout(resolve, 120));
});

async function setup(routes: Record<string, Route> = {}) {
  const api = mockApi(routes);
  render(<BackupPage />);
  await screen.findByLabelText("Backup password");
  return api;
}

const GET = "GET /api/v1/backup";
const POST = "POST /api/v1/backup";
const PASSWORD = "correct horse";

const exportButton = () => screen.getByRole("button", { name: /^Export/ }) as HTMLButtonElement;
const restoreButton = () => screen.getByRole("button", { name: /^Restor/ }) as HTMLButtonElement;
const typeIn = (label: string, value: string) =>
  fireEvent.input(screen.getByLabelText(label), { target: { value } });
const fillExport = (password = PASSWORD, confirm = PASSWORD) => {
  typeIn("Backup password", password);
  typeIn("Confirm the backup password", confirm);
};
const slb = () => new File(["SOLITEBK"], "box.slb");
const chooseBackup = (file = slb(), password = PASSWORD) => {
  fireEvent.change(screen.getByLabelText("Backup file (.slb)"), { target: { files: [file] } });
  typeIn("Password of the backup", password);
};

describe("BackupPage", () => {
  it("is titled Backup / Restore", async () => {
    await setup();
    expect(screen.getByRole("heading", { level: 1, name: "Backup / Restore" })).toBeTruthy();
  });

  it("is a max-w-xl column with a TOP_LEVEL_H1 title", async () => {
    await setup();
    const h1 = screen.getByRole("heading", { level: 1, name: "Backup / Restore" });
    expect(h1.className).toContain("sr-only");
    expect(h1.nextElementSibling!.className).toContain("max-w-xl");
  });

  it(
    "shows a refusal and a success in bordered banners, and confirms the restore with a red button",
    { timeout: 15000 },
    async () => {
      storeSession();
      await setup({
        [GET]: { status: 503, body: { error: "Busy saving, try again" } },
        [POST]: { body: { success: true, message: "Backup restored", files: 1, wifi: false } },
      });
      fillExport();
      fireEvent.click(exportButton());
      // A GET answered 503 is retried once after 1 s by the client.
      const refusal = (await screen.findByText("Busy saving, try again", {}, { timeout: 4000 }))
        .parentElement!;
      expect(refusal.className).toContain("bg-error/10");
      expect(refusal.className).toContain("border-error/30");
      chooseBackup();
      await waitFor(() => expect(restoreButton().disabled).toBe(false));
      fireEvent.click(restoreButton());
      const confirmButton = within(await screen.findByRole("dialog")).getByRole("button", {
        name: "Restore",
      });
      expect(confirmButton.className).toContain("bg-error");
      expect(confirmButton.className).toContain("text-on-status");
      fireEvent.click(confirmButton);
      const success = (await screen.findByText("Backup restored")).parentElement!;
      expect(success.className).toContain("bg-success/10");
      expect(success.className).toContain("border-success/30");
    },
  );

  it("keeps Export disabled until the two passwords are equal and 8 to 128 characters, with the reason", async () => {
    await setup({ [GET]: { body: {} } });
    expect(exportButton().disabled).toBe(true);
    fillExport("short", "short");
    expect(exportButton().disabled).toBe(true);
    expect(screen.getByText("Password must be at least 8 characters")).toBeTruthy();
    fillExport(PASSWORD, "correct horsE");
    expect(exportButton().disabled).toBe(true);
    expect(screen.getByText("Passwords do not match")).toBeTruthy();
    fillExport("x".repeat(129), "x".repeat(129));
    expect(exportButton().disabled).toBe(true);
    expect(screen.getByText("Password must be at most 128 characters")).toBeTruthy();
    fillExport("x".repeat(128), "x".repeat(128));
    expect(exportButton().disabled).toBe(false);
  });

  it("exports: GET with the token and the percent-encoded password header, then a .slb download named by the date", async () => {
    storeSession();
    const api = await setup({ [GET]: { body: {} } });
    const created: Blob[] = [];
    vi.stubGlobal("URL", {
      createObjectURL: vi.fn((b: Blob) => (created.push(b), "blob:x")),
      revokeObjectURL: vi.fn(),
    });
    const names: string[] = [];
    const click = vi.spyOn(HTMLAnchorElement.prototype, "click").mockImplementation(function (
      this: HTMLAnchorElement,
    ) {
      names.push(this.download);
    });
    const password = "mot de passe é 😀";
    fillExport(password, password);
    fireEvent.click(exportButton());
    await waitFor(() => expect(click).toHaveBeenCalled());
    expect(api.count(GET)).toBe(1);
    const at = api.calls.findIndex((c) => c.key === GET);
    expect(api.headersOf[at]!["Authorization"]).toMatch(/^Bearer /);
    expect(api.headersOf[at]!["X-Backup-Password"]).toBe(encodeURIComponent(password));
    expect(created).toHaveLength(1);
    expect(created[0]).toBeInstanceOf(Blob);
    expect(names[0]).toMatch(/^solite-backup-\d{4}-\d{2}-\d{2}\.slb$/);
  });

  it("shows the host's text when the export is refused", async () => {
    await setup({ [GET]: { status: 409, body: { error: "Backup already in progress" } } });
    fillExport();
    fireEvent.click(exportButton());
    expect(await screen.findByText("Backup already in progress")).toBeTruthy();
  });

  it("shows the server's text for a 503 on the export and a 500 on the restore", async () => {
    await setup({
      [GET]: { status: 503, body: { error: "Busy saving, try again" } },
      [POST]: { status: 500, body: { error: "Restore failed: no space left" } },
    });
    fillExport();
    fireEvent.click(exportButton());
    // A GET answered 503 is retried once after 1 s by the client.
    expect(await screen.findByText("Busy saving, try again", {}, { timeout: 4000 })).toBeTruthy();
    chooseBackup();
    await waitFor(() => expect(restoreButton().disabled).toBe(false));
    fireEvent.click(restoreButton());
    fireEvent.click(
      within(await screen.findByRole("dialog")).getByRole("button", { name: "Restore" }),
    );
    expect(await screen.findByText("Restore failed: no space left")).toBeTruthy();
  });

  it("keeps Restore disabled until a file and a password are given", async () => {
    await setup();
    expect(restoreButton().disabled).toBe(true);
    fireEvent.change(screen.getByLabelText("Backup file (.slb)"), { target: { files: [slb()] } });
    await waitFor(() => expect(restoreButton().disabled).toBe(true));
    typeIn("Password of the backup", PASSWORD);
    await waitFor(() => expect(restoreButton().disabled).toBe(false));
  });

  it("restores after the confirmation: POST of the file as octet-stream with the token and the password, the message shown", async () => {
    storeSession();
    const api = await setup({
      [POST]: {
        body: {
          success: true,
          message: "Backup restored: the box restarts, log in again after it",
          files: 5,
          wifi: false,
        },
      },
    });
    const file = slb();
    chooseBackup(file);
    await waitFor(() => expect(restoreButton().disabled).toBe(false));
    fireEvent.click(restoreButton());
    const dialog = await screen.findByRole("dialog");
    expect(within(dialog).getByText(/The account is kept/)).toBeTruthy();
    expect(api.count(POST)).toBe(0);
    fireEvent.click(within(dialog).getByRole("button", { name: "Restore" }));
    expect(
      await screen.findByText("Backup restored: the box restarts, log in again after it"),
    ).toBeTruthy();
    const at = api.calls.findIndex((c) => c.key === POST);
    expect(api.headersOf[at]!["Content-Type"]).toBe("application/octet-stream");
    expect(api.headersOf[at]!["Authorization"]).toMatch(/^Bearer /);
    expect(api.headersOf[at]!["X-Backup-Password"]).toBe(encodeURIComponent(PASSWORD));
    expect(api.calls[at]!.body).toBe(file);
  });

  it("asks for the Wi-Fi settings only when the box is ticked: ?wifi=true", async () => {
    const api = await setup({
      "POST /api/v1/backup?wifi=true": {
        body: { success: true, message: "Backup restored", files: 6, wifi: true },
      },
    });
    chooseBackup();
    fireEvent.click(screen.getByLabelText("Also restore the Wi-Fi settings"));
    await waitFor(() => expect(restoreButton().disabled).toBe(false));
    fireEvent.click(restoreButton());
    const dialog = await screen.findByRole("dialog");
    expect(within(dialog).getByText("The Wi-Fi settings are replaced too.")).toBeTruthy();
    expect(within(dialog).queryByText(/accounts and passwords of the backup/)).toBeNull();
    fireEvent.click(within(dialog).getByRole("button", { name: "Restore" }));
    expect(await screen.findByText("Backup restored")).toBeTruthy();
    expect(api.count("POST /api/v1/backup?wifi=true")).toBe(1);
    expect(api.count(POST)).toBe(0);
  });

  it("asks for the accounts only when the box is ticked: ?accounts=true, with its confirmation line", async () => {
    const api = await setup({
      "POST /api/v1/backup?accounts=true": {
        body: { success: true, message: "Backup restored", files: 9, wifi: false, accounts: true },
      },
    });
    chooseBackup();
    fireEvent.click(screen.getByLabelText("Also restore the accounts"));
    await waitFor(() => expect(restoreButton().disabled).toBe(false));
    fireEvent.click(restoreButton());
    const dialog = await screen.findByRole("dialog");
    expect(
      within(dialog).getByText(/accounts and passwords of the backup replace Solite's own/),
    ).toBeTruthy();
    expect(within(dialog).queryByText("The Wi-Fi settings are replaced too.")).toBeNull();
    expect(within(dialog).queryByText(/The account is kept/)).toBeNull();
    fireEvent.click(within(dialog).getByRole("button", { name: "Restore" }));
    expect(await screen.findByText("Backup restored")).toBeTruthy();
    expect(api.count("POST /api/v1/backup?accounts=true")).toBe(1);
    expect(api.count(POST)).toBe(0);
  });

  it("asks for both with ?wifi=true&accounts=true", async () => {
    const api = await setup({
      "POST /api/v1/backup?wifi=true&accounts=true": {
        body: { success: true, message: "Backup restored", files: 9, wifi: true, accounts: true },
      },
    });
    chooseBackup();
    fireEvent.click(screen.getByLabelText("Also restore the Wi-Fi settings"));
    fireEvent.click(screen.getByLabelText("Also restore the accounts"));
    await waitFor(() => expect(restoreButton().disabled).toBe(false));
    fireEvent.click(restoreButton());
    const dialog = await screen.findByRole("dialog");
    fireEvent.click(within(dialog).getByRole("button", { name: "Restore" }));
    expect(await screen.findByText("Backup restored")).toBeTruthy();
    expect(api.count("POST /api/v1/backup?wifi=true&accounts=true")).toBe(1);
  });

  it("sends nothing when the confirmation is cancelled", async () => {
    const api = await setup({ [POST]: { body: {} } });
    chooseBackup();
    await waitFor(() => expect(restoreButton().disabled).toBe(false));
    fireEvent.click(restoreButton());
    const dialog = await screen.findByRole("dialog");
    fireEvent.click(within(dialog).getByRole("button", { name: "Cancel" }));
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(api.count(POST)).toBe(0);
  });

  it("shows Restoring... and disables the button while the upload runs", async () => {
    let release: () => void = () => {};
    const gate = new Promise<void>((resolve) => (release = resolve));
    await setup({
      [POST]: async () => {
        await gate;
        return { body: { success: true, message: "Backup restored", files: 1, wifi: false } };
      },
    });
    chooseBackup();
    await waitFor(() => expect(restoreButton().disabled).toBe(false));
    fireEvent.click(restoreButton());
    fireEvent.click(
      within(await screen.findByRole("dialog")).getByRole("button", { name: "Restore" }),
    );
    const busy = await screen.findByRole("button", { name: "Restoring..." });
    expect((busy as HTMLButtonElement).disabled).toBe(true);
    release();
    expect(await screen.findByText("Backup restored")).toBeTruthy();
  });

  it("shows the host's text when the restore is refused (wrong password)", async () => {
    await setup({ [POST]: { status: 400, body: { error: "Wrong backup password" } } });
    chooseBackup();
    await waitFor(() => expect(restoreButton().disabled).toBe(false));
    fireEvent.click(restoreButton());
    fireEvent.click(
      within(await screen.findByRole("dialog")).getByRole("button", { name: "Restore" }),
    );
    expect(await screen.findByText("Wrong backup password")).toBeTruthy();
  });

  it("shows the hint of a confirmRequired refusal", async () => {
    await setup({
      [POST]: {
        status: 403,
        body: { error: "Press the button on the box, then try again", confirmRequired: true },
      },
    });
    chooseBackup();
    await waitFor(() => expect(restoreButton().disabled).toBe(false));
    fireEvent.click(restoreButton());
    fireEvent.click(
      within(await screen.findByRole("dialog")).getByRole("button", { name: "Restore" }),
    );
    expect(await screen.findByText("Press the button on the box, then try again")).toBeTruthy();
  });
});

describe("BackupPage, Factory reset (spec 073, R2)", () => {
  const RESET = "POST /api/v1/system/factory-reset";
  const open = () => fireEvent.click(screen.getByRole("button", { name: "Factory reset" }));

  it("shows the Backup card, then the Factory reset card", async () => {
    await setup();
    const cards = Array.from(document.querySelectorAll("section")).map(
      (c) => c.querySelector("h2")!.textContent,
    );
    expect(cards).toEqual(["Backup", "Factory reset"]);
  });

  it("asks for a confirmation first, and Cancel sends nothing", async () => {
    const api = await setup();
    open();
    const dialog = screen.getByRole("dialog", { name: "Erase everything?" });
    fireEvent.click(within(dialog).getByRole("button", { name: "Cancel" }));
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(api.count(RESET)).toBe(0);
  });

  it("success: sends {} as JSON, clears the tokens and shows the first-start state", async () => {
    storeSession();
    useAuth.setState({ isAuthenticated: true, loading: false, setupRequired: false });
    const api = await setup({ [RESET]: { status: 204 } });
    open();
    fireEvent.click(screen.getByRole("button", { name: "Erase everything" }));
    await waitFor(() => expect(useAuth.getState().setupRequired).toBe(true));
    expect(api.calls.find((c) => c.key === RESET)!.body).toEqual({});
    expect(useAuth.getState().isAuthenticated).toBe(false);
    expect(localStorage.getItem("sowel_refresh_token")).toBeNull();
  });

  it("refusal: shows the host's text and keeps the session", async () => {
    storeSession();
    useAuth.setState({ isAuthenticated: true, loading: false, setupRequired: false });
    await setup({
      [RESET]: {
        status: 403,
        body: { error: "Press the button on the box, then try again", confirmRequired: true },
      },
    });
    open();
    fireEvent.click(screen.getByRole("button", { name: "Erase everything" }));
    expect(await screen.findByText("Press the button on the box, then try again")).toBeTruthy();
    expect(useAuth.getState().isAuthenticated).toBe(true);
    expect(localStorage.getItem("sowel_refresh_token")).toBe("refresh-0");
  });
});
