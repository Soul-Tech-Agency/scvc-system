"use client";

import { parseAsString, useQueryState } from "nuqs";

import { InputPurchaseFormPage } from "@/features/finance/components/input-purchase-form";
import { InputPurchaseFromNotePage } from "@/features/finance/components/input-purchase-from-note";
import { ExpenseFormGate } from "@/features/procurement/components/expense-form-gate";

export function InputPurchaseCreateView() {
  const [noteId] = useQueryState("nota", parseAsString);
  if (noteId) return <InputPurchaseFromNotePage noteId={noteId} />;
  return (
    <ExpenseFormGate kind="input_purchase" title="Registrar compra de insumos">
      {(preset) => <InputPurchaseFormPage key={preset?.requestId} preset={preset} />}
    </ExpenseFormGate>
  );
}
