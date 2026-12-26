"use client";

import { TitleCreatePage } from "@/features/finance/components/title-form";
import { ExpenseFormGate } from "@/features/procurement/components/expense-form-gate";

export function PayableCreateView() {
  return (
    <ExpenseFormGate kind="title" title="Nova conta a pagar">
      {(preset) => <TitleCreatePage key={preset?.requestId} kind="payable" preset={preset} />}
    </ExpenseFormGate>
  );
}
