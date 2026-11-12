import { FreshPage } from "@/components/shared/fresh-page";
import { ActiveCompanyHome } from "@/components/shared/home-redirect";
import { ContractsSummaryHome } from "@/features/finance/components/unsigned-contracts-card";
import { IncompletePartnersCard } from "@/features/party/components/incomplete-partners-card";

export default function HomePage() {
  return (
    <FreshPage>
      <ContractsSummaryHome fallback={<ActiveCompanyHome />} attention={<IncompletePartnersCard />} />
    </FreshPage>
  );
}
