// Solite's own: a refused order, said at the bottom of the screen, above the phone's sheets.
import { useOrderNotice } from "../../store/useOrderNotice";

export function OrderNotice() {
  const notice = useOrderNotice((s) => s.notice);
  if (!notice) return null;
  return (
    <p
      role="alert"
      className="fixed z-[60] left-4 right-4 bottom-20 md:left-auto md:bottom-4 md:max-w-sm px-4 py-3 rounded-md bg-error text-on-status text-small shadow-lg"
    >
      {notice}
    </p>
  );
}
