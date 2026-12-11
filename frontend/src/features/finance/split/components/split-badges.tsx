import { CircleCheck, CircleDashed, CircleHelp, PackageCheck, TriangleAlert } from "lucide-react";

import { StatusBadge } from "@/components/shared/status-badge";

import { SPLIT_TEXTS } from "../lib/texts";

export function CompleteContractBadge({ label = SPLIT_TEXTS.complete }: { label?: string }) {
  return <StatusBadge variant="info" icon={PackageCheck} label={label} />;
}

export function OverContractBadge() {
  return <StatusBadge variant="warning" icon={TriangleAlert} label={SPLIT_TEXTS.overContract} />;
}

export function AwaitingFixationBadge() {
  return <StatusBadge variant="info" icon={CircleHelp} label={SPLIT_TEXTS.toFix} />;
}

export function TicketRevertedBadge() {
  return (
    <StatusBadge
      variant="warning"
      icon={TriangleAlert}
      label={SPLIT_TEXTS.ticketReverted}
      title={SPLIT_TEXTS.ticketRevertedLine}
    />
  );
}

export function ContractFlagBadges({ complete, overDelivered }: { complete: boolean; overDelivered: boolean }) {
  return (
    <>
      {complete ? <CompleteContractBadge /> : null}
      {overDelivered ? <OverContractBadge /> : null}
    </>
  );
}

export type AllocationStatus = "allocated" | "partly" | "none";

export function allocationStatusOf(allocationCount: number, unallocated: number): AllocationStatus {
  if (allocationCount === 0) return "none";
  return unallocated > 0 ? "partly" : "allocated";
}

export function AllocationStatusBadge({ status }: { status: AllocationStatus }) {
  if (status === "allocated") return <StatusBadge variant="success" icon={CircleCheck} label={SPLIT_TEXTS.allocated} />;
  if (status === "partly") return <StatusBadge variant="warning" icon={TriangleAlert} label={SPLIT_TEXTS.partlyAllocated} />;
  return <StatusBadge variant="outline" icon={CircleDashed} label={SPLIT_TEXTS.notAllocated} />;
}
