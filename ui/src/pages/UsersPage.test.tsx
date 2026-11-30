import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/preact";
import { afterEach, describe, expect, it, vi } from "vitest";
import { authTokens, mockApi, resetStores } from "../test-utils";
import { useAuth } from "../store/useAuth";
import { UsersPage } from "./UsersPage";

afterEach(() => {
  cleanup();
  resetStores();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

const user = (id: string, username: string, role: "admin" | "standard", enabled = true) => ({
  ...authTokens().user,
  id,
  username,
  displayName: username.toUpperCase(),
  role,
  enabled,
});

// The first account (u1), the logged in administrator, then two others.
const USERS = [
  user("u1", "admin", "admin"),
  user("u2", "lea", "standard"),
  user("u3", "tom", "admin"),
];

function show(users = USERS, extra: Record<string, unknown> = {}) {
  useAuth.setState({ user: users[1] ?? users[0] }); // the session: Lea unless the test sets another
  const api = mockApi({
    "GET /api/v1/users": { body: users },
    ...(extra as Record<string, never>),
  });
  render(<UsersPage />);
  return api;
}

const row = (name: string) =>
  screen.getByText(name).closest("div.flex.items-center.justify-between")!;

describe("UsersPage (spec 077, R6)", () => {
  it("lists the accounts with their name, @username, role select and enabled pill", async () => {
    useAuth.setState({ user: USERS[0] });
    mockApi({ "GET /api/v1/users": { body: USERS } });
    render(<UsersPage />);
    expect(await screen.findByText("LEA")).toBeTruthy();
    expect(screen.getByRole("heading", { level: 1, name: "Users" })).toBeTruthy();
    expect(screen.getByText("@lea")).toBeTruthy();
    const lea = row("LEA");
    expect((within(lea as HTMLElement).getByRole("combobox") as HTMLSelectElement).value).toBe(
      "standard",
    );
    expect(within(lea as HTMLElement).getByRole("button", { name: "Enabled" })).toBeTruthy();
  });

  it("creates an account: the form checks 8 characters with Sowel's text, then posts", async () => {
    useAuth.setState({ user: USERS[0] });
    const api = mockApi({
      "GET /api/v1/users": { body: USERS },
      "POST /api/v1/users": { status: 201, body: user("u4", "zoe", "standard") },
    });
    render(<UsersPage />);
    await screen.findByText("LEA");
    fireEvent.click(screen.getByRole("button", { name: "Add user" }));
    fireEvent.input(screen.getByLabelText("Username"), { target: { value: "zoe" } });
    fireEvent.input(screen.getByLabelText("Display name"), { target: { value: "Zoe" } });
    fireEvent.input(screen.getByLabelText("Password"), { target: { value: "1234567" } });
    fireEvent.click(screen.getByRole("button", { name: "Create" }));
    expect(await screen.findByText("Password must be at least 8 characters")).toBeTruthy();
    expect(api.count("POST /api/v1/users")).toBe(0);
    fireEvent.input(screen.getByLabelText("Password"), { target: { value: "12345678" } });
    fireEvent.change(screen.getByLabelText("Role"), { target: { value: "admin" } });
    fireEvent.click(screen.getByRole("button", { name: "Create" }));
    await waitFor(() => expect(api.count("POST /api/v1/users")).toBe(1));
    expect(api.calls.find((c) => c.key === "POST /api/v1/users")?.body).toEqual({
      username: "zoe",
      displayName: "Zoe",
      password: "12345678",
      role: "admin",
    });
    // The form closes and the list is read again.
    await waitFor(() => expect(screen.queryByLabelText("Username")).toBeNull());
    expect(api.count("GET /api/v1/users")).toBe(2);
  });

  it("shows the host's refusal of a create under the form", async () => {
    useAuth.setState({ user: USERS[0] });
    mockApi({
      "GET /api/v1/users": { body: USERS },
      "POST /api/v1/users": { status: 409, body: { error: "Username already exists" } },
    });
    render(<UsersPage />);
    await screen.findByText("LEA");
    fireEvent.click(screen.getByRole("button", { name: "Add user" }));
    fireEvent.input(screen.getByLabelText("Username"), { target: { value: "lea" } });
    fireEvent.input(screen.getByLabelText("Display name"), { target: { value: "Lea" } });
    fireEvent.input(screen.getByLabelText("Password"), { target: { value: "12345678" } });
    fireEvent.click(screen.getByRole("button", { name: "Create" }));
    expect(await screen.findByText("Username already exists")).toBeTruthy();
  });

  it("changes a role and the enabled state, and deletes after a confirm", async () => {
    useAuth.setState({ user: USERS[0] });
    const api = mockApi({
      "GET /api/v1/users": { body: USERS },
      "PUT /api/v1/users/u2": { body: USERS[1] },
      "DELETE /api/v1/users/u3": { status: 204 },
    });
    const confirm = vi.spyOn(window, "confirm").mockReturnValueOnce(false).mockReturnValue(true);
    render(<UsersPage />);
    await screen.findByText("LEA");
    const lea = row("LEA") as HTMLElement;
    fireEvent.change(within(lea).getByRole("combobox"), { target: { value: "admin" } });
    await waitFor(() => expect(api.count("PUT /api/v1/users/u2")).toBe(1));
    expect(api.calls.find((c) => c.key === "PUT /api/v1/users/u2")?.body).toEqual({
      role: "admin",
    });
    fireEvent.click(within(lea).getByRole("button", { name: "Enabled" }));
    await waitFor(() => expect(api.count("PUT /api/v1/users/u2")).toBe(2));
    expect(api.calls.filter((c) => c.key === "PUT /api/v1/users/u2")[1]?.body).toEqual({
      enabled: false,
    });
    // The first confirm is refused: nothing is sent; the second is accepted.
    const tom = row("TOM") as HTMLElement;
    fireEvent.click(within(tom).getByTitle("Delete"));
    expect(api.count("DELETE /api/v1/users/u3")).toBe(0);
    fireEvent.click(within(tom).getByTitle("Delete"));
    await waitFor(() => expect(api.count("DELETE /api/v1/users/u3")).toBe(1));
    expect(confirm).toHaveBeenLastCalledWith('Delete user "TOM"?');
  });

  it("disables the own row's role and enabled controls and gives it no trash", async () => {
    // Own account: Tom (u3, not the first).
    useAuth.setState({ user: USERS[2] });
    mockApi({ "GET /api/v1/users": { body: USERS } });
    render(<UsersPage />);
    await screen.findByText("LEA");
    const tom = row("TOM") as HTMLElement;
    expect((within(tom).getByRole("combobox") as HTMLSelectElement).disabled).toBe(true);
    expect(
      (within(tom).getByRole("button", { name: "Enabled" }) as HTMLButtonElement).disabled,
    ).toBe(true);
    expect(within(tom).queryByTitle("Delete")).toBeNull();
    // Another row keeps its controls.
    const lea = row("LEA") as HTMLElement;
    expect((within(lea).getByRole("combobox") as HTMLSelectElement).disabled).toBe(false);
    expect(within(lea).getByTitle("Delete")).toBeTruthy();
  });

  it("disables the first account's role and enabled controls and gives it no trash", async () => {
    // Own account: Tom, an administrator; the first account is the first of the list.
    useAuth.setState({ user: USERS[2] });
    mockApi({ "GET /api/v1/users": { body: USERS } });
    render(<UsersPage />);
    await screen.findByText("LEA");
    const first = row("ADMIN") as HTMLElement;
    expect((within(first).getByRole("combobox") as HTMLSelectElement).disabled).toBe(true);
    expect(
      (within(first).getByRole("button", { name: "Enabled" }) as HTMLButtonElement).disabled,
    ).toBe(true);
    expect(within(first).queryByTitle("Delete")).toBeNull();
  });

  it("shows the host's refusal of a row change above the list", async () => {
    useAuth.setState({ user: USERS[0] });
    mockApi({
      "GET /api/v1/users": { body: USERS },
      "PUT /api/v1/users/u2": { status: 400, body: { error: "Cannot remove the last admin" } },
    });
    render(<UsersPage />);
    await screen.findByText("LEA");
    fireEvent.change(within(row("LEA") as HTMLElement).getByRole("combobox"), {
      target: { value: "admin" },
    });
    expect((await screen.findByRole("alert")).textContent).toBe("Cannot remove the last admin");
  });

  it("has no MFA reset and no shared access (Sowel's cuts)", async () => {
    show();
    await screen.findByText("LEA");
    expect(screen.queryByTitle(/MFA|two-factor/i)).toBeNull();
    expect(screen.queryByText(/shared access/i)).toBeNull();
  });
});
