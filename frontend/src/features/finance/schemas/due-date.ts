import { DATE_MESSAGES } from "@/lib/form-schemas";
import { isCalendarDate } from "@/lib/validators";

export function dueDateIssue(
  due: string | null | undefined,
  operationDate: string | null | undefined,
  beforeMessage: string,
): string | null {
  if (due == null) return null;
  if (due === "") return DATE_MESSAGES.required;
  if (!isCalendarDate(due)) return DATE_MESSAGES.invalid;
  return operationDate && due < operationDate ? beforeMessage : null;
}
