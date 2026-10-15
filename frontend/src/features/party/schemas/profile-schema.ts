import { z } from "zod";

import { nameSchema } from "@/lib/form-schemas";

export const profileSchema = z.object({
  name: nameSchema({ requiredMessage: "Informe seu nome." }),
});

export type ProfileInput = z.input<typeof profileSchema>;
export type ProfileValues = z.output<typeof profileSchema>;
