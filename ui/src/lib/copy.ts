// Solite's own (spec 103): copy a value shown on the page. The Clipboard API first; a plain
// `http://` page on the home network is not a secure context and has none, so the copy then goes
// through a selection and the browser's copy command; when that fails too, the value stays
// selected for the person to copy by hand.

/** Selects the text of `element`. */
function select(element: HTMLElement): void {
  const selection = window.getSelection();
  if (!selection) return;
  const range = document.createRange();
  range.selectNodeContents(element);
  selection.removeAllRanges();
  selection.addRange(range);
}

/** True when `text` reached the clipboard; false when it is left selected in `element`. */
export async function copyText(text: string, element: HTMLElement): Promise<boolean> {
  try {
    if (navigator.clipboard?.writeText) {
      await navigator.clipboard.writeText(text);
      return true;
    }
  } catch {
    // Refused (permission, insecure context): the selection below.
  }
  select(element);
  try {
    if (document.execCommand("copy")) return true;
  } catch {
    // No copy command either: the value stays selected.
  }
  select(element);
  return false;
}
