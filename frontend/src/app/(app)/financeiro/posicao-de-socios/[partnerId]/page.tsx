import type { Metadata } from "next";

import { FreshPage } from "@/components/shared/fresh-page";
import { ShareholderPositionPage } from "@/features/finance/components/shareholder-position-page";

export const metadata: Metadata = { title: "Posição do sócio" };

export default async function ShareholderPositionRoute({
  params,
}: PageProps<"/financeiro/posicao-de-socios/[partnerId]">) {
  const { partnerId } = await params;
  return (
    <FreshPage>
      <ShareholderPositionPage partnerId={partnerId} />
    </FreshPage>
  );
}
