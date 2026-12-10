// Solite's own file: the integrations the Devices page knows by name (spec 019, R2; the pairing
// moved to the Devices page in spec 115). Sowel asks its API (`GET /api/v1/integrations`); Solite
// lists them here, one entry each: the id (the devices' `integrationId` and the API's
// `/integrations/:id`) and the label's key for the Devices tabs. A second integration is one more
// entry.

/** The id of Solite's Zigbee integration, as in the devices and the API's routes. */
export const SOLITE_INTEGRATION_ID = "solite";

export interface Integration {
  id: string;
  labelKey: string;
}

export const INTEGRATIONS: Integration[] = [
  { id: SOLITE_INTEGRATION_ID, labelKey: "discovery.integration.solite" },
];
