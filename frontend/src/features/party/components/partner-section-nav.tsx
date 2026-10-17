"use client";

import { SectionNav, type SectionNavLink } from "@/components/shared/section-nav";
import { useCan } from "@/lib/account/active-company-context";

import {
  partnerPath,
  partnerPaymentAccountsPath,
  partnerWithholdingsPath,
} from "./partner-labels";

export const PARTNER_PAGES_LABEL = "Páginas do parceiro";

export const PARTNER_PAGE_LABELS = {
  data: "Dados",
  paymentAccounts: "Contas para pagamento",
  withholdings: "Impostos retidos",
};

export function PartnerSectionNav({ partnerId }: { partnerId: string }) {
  const canReadAccounts = useCan("partner_payment_account:read");
  const canReadWithholdings = useCan("withholding_tax:read");
  const links: SectionNavLink[] = [{ href: partnerPath(partnerId), label: PARTNER_PAGE_LABELS.data }];
  if (canReadAccounts) {
    links.push({
      href: partnerPaymentAccountsPath(partnerId),
      label: PARTNER_PAGE_LABELS.paymentAccounts,
    });
  }
  if (canReadWithholdings) {
    links.push({ href: partnerWithholdingsPath(partnerId), label: PARTNER_PAGE_LABELS.withholdings });
  }
  if (links.length === 1) return null;
  return <SectionNav label={PARTNER_PAGES_LABEL} links={links} />;
}
