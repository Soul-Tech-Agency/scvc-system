import type { Metadata } from "next";

import { FreshPage } from "@/components/shared/fresh-page";
import { CompanySettings } from "@/features/party/components/company-settings";

export const metadata: Metadata = { title: "Dados da companhia" };

export default function CompanySettingsPage() {
  return (
    <FreshPage>
      <CompanySettings />
    </FreshPage>
  );
}
