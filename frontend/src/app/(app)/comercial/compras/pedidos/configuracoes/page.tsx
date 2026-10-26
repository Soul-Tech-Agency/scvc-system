import type { Metadata } from "next";

import { ProcurementSettingsPage } from "@/features/procurement/components/settings-page";

export const metadata: Metadata = { title: "Configurações dos pedidos de compra" };

export default function ProcurementSettingsRoute() {
  return <ProcurementSettingsPage />;
}
