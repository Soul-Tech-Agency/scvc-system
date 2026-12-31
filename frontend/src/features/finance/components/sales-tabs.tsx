import { SectionNav } from "@/components/shared/section-nav";

import { useCompanyWithdrawalTexts } from "../lib/company-withdrawals";
import { COMMERCIAL_PATHS } from "../lib/paths";

const LABEL = "Vendas";

export function SalesTabs() {
  const { title } = useCompanyWithdrawalTexts();
  return (
    <SectionNav
      label={LABEL}
      links={[
        { href: COMMERCIAL_PATHS.sales, label: LABEL },
        { href: COMMERCIAL_PATHS.companyWithdrawals, label: title },
      ]}
    />
  );
}
