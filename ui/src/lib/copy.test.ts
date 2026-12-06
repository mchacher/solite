import { afterEach, describe, expect, it, vi } from "vitest";
import { copyText } from "./copy";

function shown(text: string): HTMLElement {
  const element = document.createElement("code");
  element.textContent = text;
  document.body.appendChild(element);
  return element;
}

afterEach(() => {
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
  document.body.innerHTML = "";
});

describe("copyText", () => {
  it("writes to the clipboard when the browser has one", async () => {
    const writeText = vi.fn().mockResolvedValue(undefined);
    vi.stubGlobal("navigator", { clipboard: { writeText } });
    expect(await copyText("042517", shown("042517"))).toBe(true);
    expect(writeText).toHaveBeenCalledWith("042517");
  });

  it("goes through the copy command when there is no clipboard, true when it works", async () => {
    vi.stubGlobal("navigator", {});
    const exec = vi.fn().mockReturnValue(true);
    document.execCommand = exec;
    expect(await copyText("http://192.168.1.20", shown("http://192.168.1.20"))).toBe(true);
    expect(exec).toHaveBeenCalledWith("copy");
  });

  it("leaves the element's text selected and says false when the copy command fails", async () => {
    vi.stubGlobal("navigator", {});
    document.execCommand = vi.fn().mockReturnValue(false);
    const element = shown("042517");
    expect(await copyText("042517", element)).toBe(false);
    expect(window.getSelection()?.toString()).toBe("042517");
  });

  it("falls back to the copy command when the clipboard refuses", async () => {
    const writeText = vi.fn().mockRejectedValue(new Error("denied"));
    vi.stubGlobal("navigator", { clipboard: { writeText } });
    document.execCommand = vi.fn().mockReturnValue(true);
    expect(await copyText("1", shown("1"))).toBe(true);
  });
});
