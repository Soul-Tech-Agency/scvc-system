"use client";

import { PageHeader, type PageHeaderProps } from "@/components/shared/page-header";
import { SectionNav } from "@/components/shared/section-nav";
import { useActiveCompany, useCan } from "@/lib/account/active-company-context";

import { PARTNER_CONTRACTS_PATH } from "../partner-contracts/lib/names";

export const CONTRACTS_TABS_LABEL = "Contratos";

const LINKS = [
  { href: "/comercial/contratos", label: "Compra e venda" },
  { href: "/comercial/contratos/servico", label: "Prestação de serviço" },
] as const;

const PARTNER_CONTRACTS_LINKS = [{ href: PARTNER_CONTRACTS_PATH, label: "Contratos de sócios" }];

export function ContractsTabs() {
  const isGrainMerchant = useActiveCompany()?.company.kind === "grain_merchant";
  const canReadSales = useCan("contract:read");
  const canReadServices = useCan("service_contract:read");
  if (!isGrainMerchant || !canReadSales || !canReadServices) return null;
  return <SectionNav label={CONTRACTS_TABS_LABEL} links={LINKS} />;
}

export function ContractsHeader(props: Omit<PageHeaderProps, "links" | "className">) {
  const isGrainMerchant = useActiveCompany()?.company.kind === "grain_merchant";
  const linked = useCan("partner_contract:read") && isGrainMerchant;
  return (
    <>
      <PageHeader
        {...props}
        links={linked ? PARTNER_CONTRACTS_LINKS : []}
        className={linked ? "sm:[&>div]:flex-wrap sm:[&>div>div]:shrink sm:[&>div>div]:flex-wrap" : undefined}
      />
      <ContractsTabs />
    </>
  );
}
