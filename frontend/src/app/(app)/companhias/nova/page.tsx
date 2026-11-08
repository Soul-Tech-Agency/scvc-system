import type { Metadata } from "next";

import { FreshPage } from "@/components/shared/fresh-page";
import { CompanyCreateFromUrl } from "@/features/party/components/company-create-form";

export const metadata: Metadata = { title: "Criar companhia" };

export default function CompanyCreatePage() {
  return (
    <FreshPage>
      <CompanyCreateFromUrl />
    </FreshPage>
  );
}
