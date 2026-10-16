import { z } from "zod";

import { fileSchema } from "@/lib/form-schemas";

export const CERTIFICATE_ACCEPT = ".pfx,.p12";
export const CERTIFICATE_MAX_BYTES = 65_536;

export const CERTIFICATE_MESSAGES = {
  file: "Escolha o arquivo do certificado (.pfx).",
  type: "Use o arquivo do certificado, com final .pfx ou .p12.",
  tooLarge: "O arquivo passa de 64 KB: não parece um certificado A1 (.pfx).",
  password: "Informe a senha do certificado.",
} as const;

export const CERTIFICATE_FILE_MESSAGES = {
  type: CERTIFICATE_MESSAGES.type,
  tooLarge: CERTIFICATE_MESSAGES.tooLarge,
  empty: CERTIFICATE_MESSAGES.file,
};

export const certificateSchema = z.object({
  file: fileSchema({ requiredMessage: CERTIFICATE_MESSAGES.file }),
  password: z.string().min(1, { error: CERTIFICATE_MESSAGES.password }),
});

export type CertificateInput = z.input<typeof certificateSchema>;
export type CertificateValues = z.output<typeof certificateSchema>;
