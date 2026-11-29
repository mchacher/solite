import { afterEach, expect, test, vi } from "vitest";
import { cleanup, fireEvent, render, screen } from "@testing-library/preact";
import { Plus } from "lucide-react";
import { PageHeader, PageHeaderButton } from "./PageHeader";

afterEach(cleanup);

test("the title is the page's h1, visually hidden below lg", () => {
  render(<PageHeader title="Zones" />);
  const h1 = screen.getByRole("heading", { level: 1, name: "Zones" });
  expect(h1.className).toContain("sr-only");
  expect(h1.className).toContain("lg:not-sr-only");
});

test("the subtitle and the actions render beside the title", () => {
  render(<PageHeader title="Zones" subtitle="3 zones" actions={<span>chip</span>} />);
  expect(screen.getByText("3 zones")).toBeTruthy();
  expect(screen.getByText("chip")).toBeTruthy();
});

test("the header button keeps its label as accessible name and calls back", () => {
  const onClick = vi.fn();
  render(<PageHeaderButton icon={Plus} label="Add" onClick={onClick} />);
  fireEvent.click(screen.getByRole("button", { name: "Add" }));
  expect(onClick).toHaveBeenCalledTimes(1);
});
