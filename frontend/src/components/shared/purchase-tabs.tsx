"use client";

import { ClipboardList, Wheat } from "lucide-react";

import { SectionNav } from "@/components/shared/section-nav";
import { useActiveCompany, useCan } from "@/lib/account/active-company-context";

export const PURCHASE_TABS_LABEL = "Tipos de compra";

export function PurchaseTabs() {
  const isGrainMerchant = useActiveCompany()?.company.kind === "grain_merchant";
  const canReadGrain = useCan("purchase:read");
  const canReadRequests = useCan("purchase_request:read");
  if (!isGrainMerchant || !canReadGrain || !canReadRequests) return null;
  return (
    <SectionNav
      label={PURCHASE_TABS_LABEL}
      links={[
        { href: "/comercial/compras", label: "Grão (produtores)", icon: Wheat, highlighted: true },
        { href: "/comercial/compras/pedidos", label: "Pedidos de compra", icon: ClipboardList },
      ]}
    />
  );
}
