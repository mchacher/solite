// Solite's own file (spec 075): the equipment an equipment tile shows, for the shell around it.
// Sowel keeps this context in ui/src/components/equipments/order-outcome.ts (spec 188) with the
// outcome line of the last order; the box has no order outcome (a refused order is told by the
// page), only the equipment id, which the shell turns into the title link and the mode pills.
import { createContext } from "react";

export const TileEquipmentContext = createContext<string | null>(null);
