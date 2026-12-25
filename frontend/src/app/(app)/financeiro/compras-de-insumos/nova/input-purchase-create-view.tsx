"use client";

import { InputPurchaseFormPage } from "@/features/finance/components/input-purchase-form";
import { ExpenseFormGate } from "@/features/procurement/components/expense-form-gate";

export function InputPurchaseCreateView() {
  return (
    <ExpenseFormGate kind="input_purchase" title="Registrar compra de insumos">
      {(preset) => <InputPurchaseFormPage key={preset?.requestId} preset={preset} />}
    </ExpenseFormGate>
  );
}
