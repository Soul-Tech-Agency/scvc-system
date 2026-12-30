import type { Metadata } from "next";

import { FreshPage } from "@/components/shared/fresh-page";
import { KindGate } from "@/components/shared/kind-gate";
import { ResidueSettingsPage } from "@/features/inventory/components/residue-settings-page";

export const metadata: Metadata = { title: "Resíduo da limpeza" };

export default function ResidueSettingsRoute() {
  return (
    <FreshPage>
      <KindGate href="/estoque/residuo-da-limpeza">
        <ResidueSettingsPage />
      </KindGate>
    </FreshPage>
  );
}
