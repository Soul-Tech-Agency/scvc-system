import type { Metadata } from "next";

import { CompanyCreateFromUrl } from "@/features/party/components/company-create-form";

export const metadata: Metadata = { title: "Criar companhia" };

export default function CompanyCreatePage() {
  return <CompanyCreateFromUrl />;
}
