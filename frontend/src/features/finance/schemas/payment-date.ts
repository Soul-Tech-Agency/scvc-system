import { dateSchema } from "@/lib/form-schemas";
import { todayInBrasilia } from "@/lib/period";

export const PAYMENT_DATE_FUTURE = "A data não pode ser depois de hoje.";

export function paymentDateSchema(requiredMessage: string) {
  return dateSchema({ requiredMessage }).refine((date) => date <= todayInBrasilia(), { error: PAYMENT_DATE_FUTURE });
}
