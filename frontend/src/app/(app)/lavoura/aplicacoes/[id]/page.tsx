import type { Metadata } from "next";

import { FreshPage } from "@/components/shared/fresh-page";
import { ApplicationPage } from "@/features/farming/components/application-page";

export const metadata: Metadata = { title: "Aplicação" };

export default async function ApplicationRoute({ params }: PageProps<"/lavoura/aplicacoes/[id]">) {
  const { id } = await params;
  return (
    <FreshPage>
      <ApplicationPage id={id} />
    </FreshPage>
  );
}
