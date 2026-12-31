import { TextLink } from "@/components/shared/text-link";
import { useCan, useIsOwner } from "@/lib/account/active-company-context";

export const CLOSED_HARVEST_TEXTS = {
  link: "Ver a safra",
  ownerReopens: "Só o dono da companhia pode reabrir o fechamento.",
} as const;

export function ClosedHarvestHint({ harvestId }: { harvestId: unknown }) {
  const canReadHarvests = useCan("harvest:read");
  const canReadReports = useCan("finance_report:read");
  const isOwner = useIsOwner();
  const isLinked = canReadHarvests && canReadReports && typeof harvestId === "string" && harvestId !== "";
  return (
    <>
      {isOwner ? null : <span className="block">{CLOSED_HARVEST_TEXTS.ownerReopens}</span>}
      {isLinked ? (
        <TextLink href={`/estoque/safras/${encodeURIComponent(harvestId)}`}>{CLOSED_HARVEST_TEXTS.link}</TextLink>
      ) : null}
    </>
  );
}
