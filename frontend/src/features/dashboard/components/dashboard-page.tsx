"use client";

import { useState, type ReactNode } from "react";

import { ForbiddenState } from "@/components/shared/forbidden-state";
import { PageHeader } from "@/components/shared/page-header";
import { useActiveCompany } from "@/lib/account/active-company-context";
import { isForbidden } from "@/lib/account/refresh-permissions";

import { useDashboard } from "../api/dashboard";
import { PANEL } from "../lib/texts";
import { DashboardSection } from "./dashboard-section";

export function DashboardPage({ notices }: { notices?: ReactNode }) {
  const companyId = useActiveCompany()?.company.id;
  return <CompanyDashboard key={companyId} notices={notices} />;
}

function CompanyDashboard({ notices }: { notices?: ReactNode }) {
  const layout = useDashboard();
  const [forbidden, setForbidden] = useState(false);

  if (forbidden || (layout.isLoadingError && isForbidden(layout.error))) return <ForbiddenState />;
  return (
    <div className="flex flex-col">
      <PageHeader title={PANEL.page} />
      <div className="flex flex-col gap-8">
        {notices}
        <DashboardSection onForbidden={() => setForbidden(true)} />
      </div>
    </div>
  );
}
