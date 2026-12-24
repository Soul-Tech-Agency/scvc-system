"use client";

import { useState } from "react";

import { DocumentTitle } from "@/components/shared/document-title";
import { ActiveCompanyHome } from "@/components/shared/home-redirect";
import { Skeleton } from "@/components/ui/skeleton";
import { useDashboard } from "@/features/dashboard/api/dashboard";
import { DashboardPage } from "@/features/dashboard/components/dashboard-page";
import { PANEL } from "@/features/dashboard/lib/texts";
import { ContractsNotices, useContractsNotices } from "@/features/finance/components/unsigned-contracts-card";
import { IncompletePartnersCard } from "@/features/party/components/incomplete-partners-card";
import { useActiveCompany } from "@/lib/account/active-company-context";

export function SummaryPage() {
  return <DashboardPage notices={<ContractsNotices attention={<IncompletePartnersCard />} />} />;
}

export function HomeLanding() {
  const companyId = useActiveCompany()?.company.id ?? null;
  const notices = useContractsNotices();
  const dashboard = useDashboard();
  const [shownFor, setShownFor] = useState<string | null>(null);

  const hasContent = notices === "visible" || (dashboard.data?.cards.length ?? 0) > 0;
  const isShown = companyId !== null && shownFor === companyId;
  if (hasContent && companyId !== null && !isShown) setShownFor(companyId);

  if (hasContent || isShown) {
    return (
      <>
        <DocumentTitle title={PANEL.page} />
        <SummaryPage />
      </>
    );
  }
  if (notices === "loading" || dashboard.isPending || dashboard.isFetching) {
    return (
      <div role="status" aria-label="Carregando" className="flex flex-col gap-4">
        <Skeleton className="h-8 w-40" />
        <Skeleton className="h-32 w-full md:w-1/2" />
      </div>
    );
  }
  return <ActiveCompanyHome />;
}
