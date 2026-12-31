"use client";

import type { ReactNode } from "react";

import { ErrorAlert } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { Skeleton } from "@/components/ui/skeleton";
import { useCan } from "@/lib/account/active-company-context";
import { errorMessage } from "@/lib/api/api-error";

import { areInputReceiptsActive, useFinanceSettings } from "../api/settings";

export function InputPurchaseGuard({ children }: { children: ReactNode }) {
  const canRead = useCan("input_purchase:read");
  const canReceive = useCan("input_receipt:create");
  const settings = useFinanceSettings({ enabled: !canRead && canReceive });
  if (canRead) return children;
  if (!canReceive) return <ForbiddenState />;
  if (settings.isPending) return <Skeleton className="h-48" />;
  if (!settings.data) {
    return <ErrorAlert message={errorMessage(settings.error)} onRetry={() => void settings.refetch()} />;
  }
  return areInputReceiptsActive(settings.data) ? children : <ForbiddenState />;
}
