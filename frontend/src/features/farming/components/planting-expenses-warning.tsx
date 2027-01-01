import { useQuery } from "@tanstack/react-query";
import { TriangleAlert } from "lucide-react";

import { DateTime, Money } from "@/components/shared/formatted-values";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { useCan } from "@/lib/account/active-company-context";
import { shortText } from "@/lib/short-text";

import { plantingCostsQueryOptions } from "../api/plantings";

export const PLANTING_EXPENSES_TITLE = "Este talhão já tem despesas ligadas a ele";

export function PlantingExpensesWarning({ plantingId }: { plantingId: string | null }) {
  const canRead = useCan("field_cost:read");
  const { data } = useQuery({
    ...plantingCostsQueryOptions(plantingId ?? ""),
    enabled: canRead && plantingId !== null,
  });
  const expenses = data?.expenses ?? [];
  if (expenses.length === 0) return null;
  return (
    <Alert variant="warning" role="status">
      <TriangleAlert aria-hidden="true" />
      <AlertTitle>{PLANTING_EXPENSES_TITLE}</AlertTitle>
      <AlertDescription>
        <p>
          Se uma delas pagou os produtos desta aplicação, o gasto conta duas vezes no custo do talhão. Você pode
          registrar mesmo assim.
        </p>
        <p>Os valores abaixo já estão sem os descontos das contas.</p>
        <ul aria-label="Despesas deste talhão" className="max-h-48 list-disc overflow-y-auto pl-5" tabIndex={0}>
          {expenses.map((expense) => (
            <li key={`${expense.kind}-${expense.id}`} className="wrap-anywhere">
              <DateTime value={expense.date} format="date" />
              {` · ${[shortText(expense.description), expense.category_name].filter(Boolean).join(" · ")} · `}
              <Money value={expense.amount} />
            </li>
          ))}
        </ul>
      </AlertDescription>
    </Alert>
  );
}
