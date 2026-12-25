import { z } from "zod";

import { requiredText } from "./sector-schema";

export const STEP_REQUIRED = "Informe o passo.";

export const stepSchema = z.object({ text: requiredText(STEP_REQUIRED) });

export type StepInput = z.input<typeof stepSchema>;
export type StepValues = z.output<typeof stepSchema>;
