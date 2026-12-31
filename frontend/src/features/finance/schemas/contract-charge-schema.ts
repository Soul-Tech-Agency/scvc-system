import { z } from "zod";

import { MONEY_MESSAGES, dateSchema, moneySchema } from "@/lib/form-schemas";
import { todayInBrasilia } from "@/lib/period";

import { SHORTFALL_MESSAGES } from "../service-contracts/schemas/shortfall-charge-schema";

export const contractChargeSchema = z.object({
  amount: moneySchema({ requiredMessage: MONEY_MESSAGES.positive }),
  due_on: dateSchema().refine((date) => date >= todayInBrasilia(), { error: SHORTFALL_MESSAGES.dueBeforeToday }),
});
