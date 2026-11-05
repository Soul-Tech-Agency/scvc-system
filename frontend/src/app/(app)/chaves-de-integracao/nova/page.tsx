import type { Metadata } from "next";

import { FreshPage } from "@/components/shared/fresh-page";
import { IntegrationKeyCreatePage } from "@/features/auth/components/integration-key-form";

export const metadata: Metadata = { title: "Nova chave" };

export default function IntegrationKeyCreateRoute() {
  return (
    <FreshPage>
      <IntegrationKeyCreatePage />
    </FreshPage>
  );
}
