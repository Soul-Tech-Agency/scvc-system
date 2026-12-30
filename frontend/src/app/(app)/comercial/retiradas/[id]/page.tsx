import type { Metadata } from "next";

import { FreshPage } from "@/components/shared/fresh-page";
import { WithdrawalPage } from "@/features/finance/components/withdrawal-page";

export const metadata: Metadata = { title: "Retirada" };

export default async function WithdrawalRoute({ params }: PageProps<"/comercial/retiradas/[id]">) {
  const { id } = await params;
  return (
    <FreshPage>
      <WithdrawalPage id={id} />
    </FreshPage>
  );
}
