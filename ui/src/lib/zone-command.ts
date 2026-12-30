// Solite's own file: a room's order, with what did not happen said on screen.
import { executeZoneOrder } from "../api/zones";
import i18n from "../i18n";
import { useOrderNotice } from "../store/useOrderNotice";
import { refusalText } from "./api-error";

/** Never rejects, except the setpoint's: its stepper puts the value back and says so itself. */
export async function zoneCommand(zoneId: string, key: string, value?: unknown): Promise<void> {
  const { show } = useOrderNotice.getState();
  try {
    const answer = await executeZoneOrder(zoneId, key, value);
    if (answer?.errors) show(i18n.t("orders.failed", { count: answer.errors }));
  } catch (err) {
    if (key === "allThermostatsSetpoint") throw err;
    show(refusalText(err));
  }
}
