import { TriangleAlert } from "lucide-react";

import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import type { ExpenseChange, ExpensePreset } from "@/lib/expense-preset";

import type { InstallmentInput } from "../lib/installments";

export function installmentsAfter(rows: readonly InstallmentInput[], from: ExpensePreset, to: ExpensePreset, today: string): InstallmentInput[] {
  const [before, after] = [from.boughtOn || today, to.boughtOn || today];
  if (rows.length === 1) return [{ due_on: after, amount: to.amount }];
  return rows.map((row) => (row.due_on === before ? { ...row, due_on: after } : row));
}

export function ExpenseChangeAlert({
  change,
  onTake,
  onDecided,
}: {
  change: ExpenseChange;
  onTake: (next: ExpensePreset) => void;
  onDecided: () => void;
}) {
  return (
    <Alert variant="warning" role="alert">
      <TriangleAlert aria-hidden="true" />
      <AlertTitle>O pedido mudou enquanto você preenchia</AlertTitle>
      <AlertDescription className="flex flex-col items-start gap-3">
        <p>{`Agora ele diz: ${change.text}.`}</p>
        <p>
          {change.kept
            ? "Você manteve o que está no formulário."
            : "Para registrar, escolha entre os valores novos e o que está no formulário."}
        </p>
        <div className="flex w-full flex-col gap-2 sm:flex-row">
          <Button
            type="button"
            className="max-md:h-11"
            onClick={() => {
              onTake(change.preset);
              change.take();
              onDecided();
            }}
          >
            Usar os valores novos
          </Button>
          {change.kept ? null : (
            <Button
              type="button"
              variant="outline"
              className="text-foreground max-md:h-11"
              onClick={() => {
                change.keep();
                onDecided();
              }}
            >
              Manter o que digitei
            </Button>
          )}
        </div>
      </AlertDescription>
    </Alert>
  );
}
