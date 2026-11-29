import type { TFunction } from "i18next";
import { ApiError } from "../api/client";
import { apiErrorText } from "./api-error";

/**
 * The text a form shows under its fields. A 404 carries the server's own words
 * (`Zone not found: <id>`, `Equipment not found`) which say which thing is missing; the generic
 * "does not exist" text stays where the server wrote nothing.
 */
export function formErrorText(err: unknown, t: TFunction): string {
  if (err instanceof ApiError && err.status === 404 && err.fromServer && err.message) {
    return err.message;
  }
  return apiErrorText(err, t);
}

/**
 * The text an update call shows (spec 040 R4.3): the server's own words for a 4xx or a 5xx
 * (`Please wait 12s before checking again`, `Download failed: <reason>`); the client's own text
 * only when the server gave none.
 */
export function serverErrorText(err: unknown, t: TFunction): string {
  if (err instanceof ApiError && err.fromServer && err.status >= 400 && err.message) {
    return err.message;
  }
  return formErrorText(err, t);
}
