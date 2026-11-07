import type { Metadata } from "next";

import { FreshPage } from "@/components/shared/fresh-page";
import { CompanyPickerFromUrl } from "@/features/party/components/company-picker-page";

export const metadata: Metadata = { title: "Escolha a companhia" };

export default function CompanyPickerRoute() {
  return (
    <FreshPage>
      <CompanyPickerFromUrl />
    </FreshPage>
  );
}
