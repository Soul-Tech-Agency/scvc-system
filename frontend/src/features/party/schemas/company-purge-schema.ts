import { z } from "zod";

import { CODE_MESSAGES } from "@/components/shared/code-confirmation";
import { CODE_LENGTH } from "@/components/shared/code-input";

export const PURGE_CHANNELS = ["whatsapp", "email"] as const;

export const purgeChannelSchema = z.object({ channel: z.enum(PURGE_CHANNELS) });

export type PurgeChannelValues = z.infer<typeof purgeChannelSchema>;

export const purgeCodeSchema = z.object({
  code: z.string().regex(new RegExp(`^\\d{${CODE_LENGTH}}$`), { error: CODE_MESSAGES.incomplete }),
});

export type PurgeCodeValues = z.infer<typeof purgeCodeSchema>;
