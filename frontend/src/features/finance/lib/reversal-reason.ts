import { formatDate } from "@/lib/formatters";

export const REVERSAL_REASON = { label: "Motivo do estorno", required: "Informe o motivo do estorno." };

export const EXPLAINED_REVERSAL_REASON = {
  ...REVERSAL_REASON,
  required: "Escreva o motivo do estorno (pelo menos 10 caracteres).",
  help: "Obrigatório, pelo menos 10 caracteres.",
};

export function reversedOnText(at: string, reason: string | null | undefined, statement?: string): string {
  return [`em ${formatDate(at)}`, statement, reason ? `Motivo: ${reason}` : null].filter(Boolean).join(". ");
}
