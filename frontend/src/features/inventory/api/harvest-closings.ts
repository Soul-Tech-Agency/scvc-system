import { useQuery } from "@tanstack/react-query";

import { useActiveCompany, useCan } from "@/lib/account/active-company-context";
import {
  closingsInForceQueryOptions,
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
  return { canRead: isMerchant && canReadReports, canClose: isMerchant && canCreate };
}

export function useHarvestClosingEntry(harvestId: string): HarvestClosingEntry {
  const { canRead, canClose } = useClosingAccess();
  const closings = useQuery({ ...harvestClosingsQueryOptions(harvestId, 1), enabled: canRead });
  const latest = closings.data?.data[0] ?? null;
  const closing = latest?.status === "closed" ? latest : null;
  const settled = !canRead || !closings.isPending;
  return {
    closing,
    reopened: closing === null ? latest : null,
    closeHref: canClose && settled && closing === null ? newHarvestClosingPath(harvestId) : null,
  };
}

export function useHarvestClosingLinks(): (harvestId: string) => { viewHref: string | null; closeHref: string | null } {
  const { canRead, canClose } = useClosingAccess();
  const closings = useQuery({ ...closingsInForceQueryOptions(), enabled: canRead });
  const inForce = new Map(closings.data?.data.map((closing) => [closing.harvest_id, closing.id]));
  const settled = !canRead || !closings.isPending;
  return (harvestId) => {
    const id = inForce.get(harvestId);
    return {
      viewHref: id === undefined ? null : harvestClosingPath(id),
      closeHref: canClose && settled && id === undefined ? newHarvestClosingPath(harvestId) : null,
    };
  };
}
