import type { Metadata } from "next";

import { FreshPage } from "@/components/shared/fresh-page";
import { CardCreatePage } from "@/features/finance/components/card-form";

export const metadata: Metadata = { title: "Novo cartão" };

export default function CardCreateRoute() {
  return (
    <FreshPage>
      <CardCreatePage />
    </FreshPage>
  );
}
