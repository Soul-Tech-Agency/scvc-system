import type { NegativeBalanceContent } from "@/components/shared/negative-balance-confirm";
import { isApiError } from "@/lib/api/api-error";
import type { components } from "@/lib/api/schema";
import { formatCalendarDate, formatMoney } from "@/lib/formatters";
import { shortText } from "@/lib/short-text";

type RepeatedBill = components["schemas"]["ErrorDuplicateTitle"];

export const REPEATED_BILL = "possible_duplicate_title";

const HIDDEN_BILL = "Uma conta que você não pode ver";

export function isRepeatedBill(error: unknown): boolean {
  return isApiError(error) && error.code === REPEATED_BILL;
}

export function repeatedBillContent(refusal: unknown): NegativeBalanceContent {
  const found = isApiError(refusal) ? refusal.details.duplicates : null;
  const bills: RepeatedBill[] = Array.isArray(found) ? found : [];
  return {
    title: "Esta conta parece repetida",
    description: (
      <>
        <span className="block">Já existe conta do mesmo parceiro, com o mesmo valor e o mesmo vencimento:</span>
        {bills.map((bill, index) => (
          <span key={bill.id ?? index} className="mt-2 block break-words font-medium text-foreground">
            {`${shortText(bill.description ?? HIDDEN_BILL)}: ${formatMoney(bill.amount)}, vencimento em ${formatCalendarDate(bill.due_on)}`}
          </span>
        ))}
        <span className="mt-2 block">Se for outra conta, salve assim mesmo.</span>
      </>
    ),
    confirmLabel: "Salvar assim mesmo",
    pendingLabel: "Salvando…",
  };
}
