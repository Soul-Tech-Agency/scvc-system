import type { Metadata } from "next";

import { FreshPage } from "@/components/shared/fresh-page";
import { IntegrationKeyEditPage } from "@/features/auth/components/integration-key-form";

export const metadata: Metadata = { title: "Chaves de integração" };

export default async function IntegrationKeyEditRoute({
  params,
}: {
  params: Promise<{ id: string }>;
}) {
  const { id } = await params;
  return (
    <FreshPage>
      <IntegrationKeyEditPage id={id} />
    </FreshPage>
  );
}
