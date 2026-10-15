import type { Metadata } from "next";

import { CompanyPickerFromUrl } from "@/features/party/components/company-picker-page";

export const metadata: Metadata = { title: "Escolha a companhia" };

export default function CompanyPickerRoute() {
  return <CompanyPickerFromUrl />;
}
