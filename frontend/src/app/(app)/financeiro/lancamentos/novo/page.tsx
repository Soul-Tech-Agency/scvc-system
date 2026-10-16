import type { Metadata } from "next";
import { Suspense } from "react";

import { TransactionFormPage } from "@/features/finance/components/transaction-form";

export const metadata: Metadata = { title: "Novo lançamento" };

export default function TransactionCreateRoute() {
  return (
    <Suspense>
      <TransactionFormPage />
    </Suspense>
  );
}
