"use client";

import { SectionNav } from "@/components/shared/section-nav";
import { useActiveCompany, useCan } from "@/lib/account/active-company-context";

export const CONTRACTS_TABS_LABEL = "Contratos";

const LINKS = [
  { href: "/comercial/contratos", label: "Compra e venda" },
  { href: "/comercial/contratos/servico", label: "Prestação de serviço" },
] as const;

export function ContractsTabs() {
  const isGrainMerchant = useActiveCompany()?.company.kind === "grain_merchant";
  const canReadSales = useCan("contract:read");
  const canReadServices = useCan("service_contract:read");
  if (!isGrainMerchant || !canReadSales || !canReadServices) return null;
  return <SectionNav label={CONTRACTS_TABS_LABEL} links={LINKS} />;
}
