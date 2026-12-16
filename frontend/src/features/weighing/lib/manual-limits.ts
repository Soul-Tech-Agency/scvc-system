export const MANUAL_GROSS_CONFIRM_FROM_KG = 60_000;
export const MANUAL_GROSS_MAX_KG = 100_000;
export const MANUAL_MAX_TRAILER_PLATES = 5;
export const MANUAL_TEXT_MAX = 200;
export const MANUAL_REASON_OTHER_MIN = 10;
export const MANUAL_SOURCE_DOCUMENT_MAX = 60;
export const MANUAL_SOURCE_DOCUMENT_COUNTER_FROM = 48;
export const MANUAL_OWN_STOCK = "estoque-da-companhia";
export const MANUAL_EXCLUDED_PARTNER_TYPES = ["broker", "employee", "supplier"] as const;

export const MANUAL_LIMIT_MESSAGES = {
  grossAboveMax: "O peso bruto não pode passar de 100.000 kg.",
  trailerPlatesMax: "Informe no máximo 5 placas da carreta.",
  textLong: "Use no máximo 200 caracteres.",
  sourceDocumentLong: "Use no máximo 60 caracteres.",
};
