import { FreshPage } from "@/components/shared/fresh-page";
import { ActiveCompanyHome } from "@/components/shared/home-redirect";
import { ContractsSummaryHome } from "@/features/finance/components/unsigned-contracts-card";

export default function HomePage() {
  return (
    <FreshPage>
      <ContractsSummaryHome fallback={<ActiveCompanyHome />} />
    </FreshPage>
  );
}
