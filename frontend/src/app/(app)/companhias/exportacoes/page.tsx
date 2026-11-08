import type { Metadata } from "next";

import { FreshPage } from "@/components/shared/fresh-page";
import { COMPANY_EXPORTS_TEXTS } from "@/features/data_export/components/company-export-texts";
import { CompanyExportsPage } from "@/features/data_export/components/company-exports-page";

export const metadata: Metadata = { title: COMPANY_EXPORTS_TEXTS.title };

export default function CompanyExportsRoute() {
  return (
    <FreshPage>
      <CompanyExportsPage />
    </FreshPage>
  );
}
