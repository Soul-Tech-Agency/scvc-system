import type { Metadata } from "next";

import { FreshPage } from "@/components/shared/fresh-page";
import { ImportStartPage } from "@/features/fiscal/import/import-start-page";

export const metadata: Metadata = { title: "Importar notas" };

export default function ImportRoute() {
  return (
    <FreshPage>
      <ImportStartPage />
    </FreshPage>
  );
}
