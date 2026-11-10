import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { TransactionEditPage } from "@/features/finance/components/transaction-edit-page";

export const metadata: Metadata = { title: "Editar lançamento" };

export default async function TransactionEditRoute({ params }: PageProps<"/financeiro/lancamentos/[id]/editar">) {
  const { id } = await params;
  return (
    <FreshPage>
      <Suspense>
        <TransactionEditPage id={id} />
      </Suspense>
    </FreshPage>
  );
}
