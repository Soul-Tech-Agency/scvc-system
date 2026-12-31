"use client";

import { SectionNav, type SectionNavLink } from "@/components/shared/section-nav";
import { useActiveCompany, useCan } from "@/lib/account/active-company-context";
import { SHAREHOLDER_ACCOUNT_READ } from "@/lib/permissions";
import { useIsShareholder } from "@/lib/records/shareholders";

import {
  partnerPath,
  partnerPaymentAccountsPath,
  partnerPositionPath,
  partnerWithholdingsPath,
} from "./partner-labels";

export const PARTNER_PAGES_LABEL = "Páginas do parceiro";

export const PARTNER_PAGE_LABELS = {
  data: "Dados",
  paymentAccounts: "Contas para pagamento",
  withholdings: "Impostos retidos",
  position: "Posição do sócio",
};

export function PartnerSectionNav({ partnerId, current }: { partnerId: string; current?: "position" }) {
  const canReadAccounts = useCan("partner_payment_account:read");
  const isGrainMerchant = useActiveCompany()?.company.kind === "grain_merchant";
  const canReadWithholdings = useCan("withholding_tax:read") && isGrainMerchant;
  const canReadPosition = useCan(SHAREHOLDER_ACCOUNT_READ) && isGrainMerchant;
  const onPosition = current === "position";
  const isShareholder = useIsShareholder(partnerId, { enabled: canReadPosition && !onPosition });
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
  if (canReadPosition && (onPosition || isShareholder)) {
    links.push({ href: partnerPositionPath(partnerId), label: PARTNER_PAGE_LABELS.position });
  }
  if (links.length === 1) return null;
  return <SectionNav label={PARTNER_PAGES_LABEL} links={links} />;
}
