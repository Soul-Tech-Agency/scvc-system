import { ActiveCompanyHome } from "@/components/shared/home-redirect";
import { ContractsSummaryHome } from "@/features/finance/components/unsigned-contracts-card";

export default function HomePage() {
  return <ContractsSummaryHome fallback={<ActiveCompanyHome />} />;
}
