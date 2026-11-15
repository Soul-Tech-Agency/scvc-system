import { NuqsTestingAdapter, type OnUrlUpdateFunction } from "nuqs/adapters/testing";
import type { ReactElement } from "react";

import type { ActiveCompany } from "@/lib/account/active-company-context";

import { renderInCompany } from "../render";

export function renderPayrollPage(
  ui: ReactElement,
  {
    membership,
    searchParams = "",
    onUrlUpdate,
  }: { membership?: ActiveCompany["membership"]; searchParams?: string; onUrlUpdate?: OnUrlUpdateFunction } = {},
) {
  return renderInCompany(
    <NuqsTestingAdapter searchParams={searchParams} onUrlUpdate={onUrlUpdate} hasMemory>
      {ui}
    </NuqsTestingAdapter>,
    membership ? { membership } : {},
  );
}
