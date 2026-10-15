import type { Metadata } from "next";

import { CompanySettings } from "@/features/party/components/company-settings";

export const metadata: Metadata = { title: "Dados da companhia" };

export default function CompanySettingsPage() {
  return <CompanySettings />;
}
