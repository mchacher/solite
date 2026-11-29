import { cleanup, fireEvent, render, screen } from "@testing-library/preact";
import { afterEach, describe, expect, it, vi } from "vitest";
import { HeaderPill } from "../layout/HeaderPill";
import { Switch } from "./Switch";

afterEach(cleanup);

describe("tap areas (Sowel's hit-44)", () => {
  it("the switch carries hit-44 and still toggles", () => {
    const onChange = vi.fn();
    render(<Switch checked={false} onChange={onChange} label="Power" />);
    const sw = screen.getByRole("switch", { name: "Power" });
    expect(sw.className).toContain("hit-44");
    fireEvent.click(sw);
    expect(onChange).toHaveBeenCalledWith(true, expect.anything());
  });

  it("the header pill carries hit-44 as a link and as a button", () => {
    render(
      <>
        <HeaderPill icon={<i />} tone="info" title="as link" href="#/version" />
        <HeaderPill icon={<i />} tone="info" title="as button" onClick={() => {}} />
      </>,
    );
    expect(screen.getByRole("link", { name: "as link" }).className).toContain("hit-44");
    expect(screen.getByRole("button", { name: "as button" }).className).toContain("hit-44");
  });
});
