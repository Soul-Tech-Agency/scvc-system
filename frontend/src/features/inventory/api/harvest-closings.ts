import { keepPreviousData, useQuery } from "@tanstack/react-query";

import { useActiveCompany, useCan } from "@/lib/account/active-company-context";
import {
  closingsInForceQueryOptions,
  harvestClosingPageQueryOptions,
  harvestClosingPath,
  harvestClosingsQueryOptions,
  newHarvestClosingPath,
  type HarvestClosing,
} from "@/lib/records/harvest-closings";

export type HarvestClosingEntry = {
  closing: HarvestClosing | null;
  reopened: HarvestClosing | null;
  closeHref: string | null;
};

function useClosingAccess() {
  const isMerchant = useActiveCompany()?.company.kind === "grain_merchant";
  const canReadReports = useCan("finance_report:read");
  const canCreate = useCan("harvest_closing:create");
  const canRead = isMerchant && canReadReports;
  return { canRead, canClose: canRead && canCreate };
}

export function useHarvestClosingEntry(harvestId: string): HarvestClosingEntry {
  const { canRead, canClose } = useClosingAccess();
  const closings = useQuery({ ...harvestClosingsQueryOptions(harvestId, 1), enabled: canRead });
  const latest = closings.data?.data[0] ?? null;
  const closing = latest?.status === "closed" ? latest : null;
  return {
    closing,
    reopened: closing === null ? latest : null,
    closeHref: canClose && closings.data !== undefined && closing === null ? newHarvestClosingPath(harvestId) : null,
  };
}

export type HarvestClosingLinks = { viewHref: string | null; closeHref: string | null; outdated: boolean };

export function useHarvestClosingLinks(): (harvestId: string) => HarvestClosingLinks {
  const { canRead, canClose } = useClosingAccess();
  const closings = useQuery({ ...closingsInForceQueryOptions(), enabled: canRead });
  const inForce = new Map(closings.data?.map((closing) => [closing.harvest_id, closing]));
  return (harvestId) => {
    const closing = inForce.get(harvestId);
    return {
      viewHref: closing === undefined ? null : harvestClosingPath(closing.id),
      closeHref: canClose && closings.data !== undefined && closing === undefined ? newHarvestClosingPath(harvestId) : null,
      outdated: closing?.outdated ?? false,
    };
  };
}

export function useCanReadHarvestClosings(): boolean {
  return useClosingAccess().canRead;
}

export function useHarvestClosingPage(page: number, perPage: number) {
  return useQuery({ ...harvestClosingPageQueryOptions(page, perPage), placeholderData: keepPreviousData });
}
