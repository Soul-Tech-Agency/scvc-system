import { SectionNav } from "@/components/shared/section-nav";

import { COMPANY_WITHDRAWAL_TEXTS } from "../lib/company-withdrawals";
import { COMMERCIAL_PATHS } from "../lib/paths";

const LABEL = "Vendas";

const LINKS = [
  { href: COMMERCIAL_PATHS.sales, label: LABEL },
  { href: COMMERCIAL_PATHS.companyWithdrawals, label: COMPANY_WITHDRAWAL_TEXTS.title },
];

export function SalesTabs() {
  return <SectionNav label={LABEL} links={LINKS} />;
}
