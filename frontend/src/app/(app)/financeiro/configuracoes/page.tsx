import type { Metadata } from "next";

import { FinanceSettingsPage } from "@/features/finance/components/settings-page";

export const metadata: Metadata = { title: "Configurações do financeiro" };

export default function FinanceSettingsRoute() {
  return <FinanceSettingsPage />;
}
