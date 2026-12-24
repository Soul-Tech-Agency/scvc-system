"use client";

import { useState, type ReactNode } from "react";

import { ForbiddenState } from "@/components/shared/forbidden-state";
import { PageHeader } from "@/components/shared/page-header";
import { isForbidden } from "@/lib/account/refresh-permissions";

import { useDashboard } from "../api/dashboard";
import { PANEL } from "../lib/texts";
import { DashboardSection } from "./dashboard-section";

export function DashboardPage({ notices }: { notices?: ReactNode }) {
  const layout = useDashboard();
  const [forbidden, setForbidden] = useState(false);

  if (forbidden || isForbidden(layout.error)) return <ForbiddenState />;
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
