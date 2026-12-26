"use client";

import { useState } from "react";

import { ForbiddenState } from "@/components/shared/forbidden-state";
import { PageHeader } from "@/components/shared/page-header";
import { useActiveCompany } from "@/lib/account/active-company-context";
import { isForbidden } from "@/lib/account/refresh-permissions";

import { useDashboard } from "../api/dashboard";
import { PANEL } from "../lib/texts";
import { DashboardSection } from "./dashboard-section";

export function DashboardPage() {
  const companyId = useActiveCompany()?.company.id;
  return <CompanyDashboard key={companyId} />;
}

function CompanyDashboard() {
  const layout = useDashboard();
  const [forbidden, setForbidden] = useState(false);

  if (forbidden || (layout.isLoadingError && isForbidden(layout.error))) return <ForbiddenState />;
  return (
    <div className="flex flex-col">
      <PageHeader title={PANEL.page} />
      <DashboardSection onForbidden={() => setForbidden(true)} />
    </div>
  );
}
