import { z } from "zod";

import { nameSchema } from "@/lib/form-schemas";

export const INTEGRATION_KEY_MESSAGES = {
  name: "Informe um nome para a chave.",
  permissions: "Marque pelo menos uma permissão.",
};

export const integrationKeySchema = z.object({
  name: nameSchema({ requiredMessage: INTEGRATION_KEY_MESSAGES.name }),
  permissions: z.array(z.string()).min(1, { error: INTEGRATION_KEY_MESSAGES.permissions }),
});

export type IntegrationKeyFormInput = z.input<typeof integrationKeySchema>;
export type IntegrationKeyFormValues = z.output<typeof integrationKeySchema>;
