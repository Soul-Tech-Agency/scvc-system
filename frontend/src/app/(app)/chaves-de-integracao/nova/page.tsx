import type { Metadata } from "next";

import { IntegrationKeyCreatePage } from "@/features/auth/components/integration-key-form";

export const metadata: Metadata = { title: "Nova chave" };

export default function IntegrationKeyCreateRoute() {
  return <IntegrationKeyCreatePage />;
}
