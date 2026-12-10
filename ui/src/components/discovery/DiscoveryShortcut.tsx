// Solite's own file (spec 115, R3): `#/discovery` and `#/discovery/<integration>` open the Devices
// page and, for an administrator, allow pairing unless it is already open (the countdown goes on).
// The address is replaced by `#/devices`, so Back does not come back here and a reload does not
// allow pairing again. A standard user only lands on the page: no pairing, no error.
import { useEffect } from "react";
import { useAuth } from "../../store/useAuth";
import { usePairing } from "../../store/usePairing";

export function DiscoveryShortcut() {
  const user = useAuth((s) => s.user);
  useEffect(() => {
    if (!user) return;
    window.location.replace("#/devices");
    if (user.role !== "admin") return;
    void (async () => {
      // Read the window first: another tab may have opened it already.
      await usePairing.getState().refresh();
      if (!usePairing.getState().open) await usePairing.getState().start();
    })();
  }, [user]);
  return null;
}
