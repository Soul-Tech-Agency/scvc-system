import { errorMessage } from "@/lib/api/api-error";
import { notify } from "@/lib/notify";

export function sayReadError(error: unknown): undefined {
  notify.error(errorMessage(error));
}
