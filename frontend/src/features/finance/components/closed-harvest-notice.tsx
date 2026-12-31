"use client";

import { TriangleAlert } from "lucide-react";

import { ClosedHarvestHint } from "@/components/shared/closed-harvest-hint";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { useCan } from "@/lib/account/active-company-context";
import { harvestText } from "@/lib/records/harvests";

import { useHarvestClosings } from "../api/harvest-closings";

export function ClosedHarvestNotice({
  harvestId,
  refused = false,
}: {
  harvestId: string | null;
  refused?: boolean;
}) {
  const canReadClosings = useCan("finance_report:read");
  const { data } = useHarvestClosings(harvestId, 1, { enabled: canReadClosings });
  const latest = data?.data[0];
  if (refused) {
    return (
      <div className="flex flex-col items-start gap-1 text-sm">
        <ClosedHarvestHint harvestId={harvestId} />
      </div>
    );
  }
  if (latest?.status !== "closed") return null;
  const harvest = latest.harvest_name ? `A ${harvestText(latest.harvest_name)}` : "Esta safra";
  return (
    <Alert variant="warning" role="status">
      <TriangleAlert aria-hidden="true" />
      <AlertDescription className="flex flex-col items-start gap-1">
        <p>{`${harvest} está fechada. Esta compra só será aceita depois que a safra for reaberta.`}</p>
        <ClosedHarvestHint harvestId={latest.harvest_id} />
      </AlertDescription>
    </Alert>
  );
}
