"use client";

import Link from "next/link";

import { useCan } from "@/lib/account/active-company-context";

import { useCommissions } from "../api/commissions";
import { useFixation } from "../api/fixations";
import { titleOriginLabel } from "../lib/labels";
import { ORIGIN_READ_PERMISSIONS, contractPath, titleOriginPath, type TitleOriginOf } from "../lib/paths";
import { TextLink } from "@/components/shared/text-link";

export function useFixationContractHref(fixationId: string | null): string | null {
  const canReadFixation = useCan("fixation:read");
  const canReadContract = useCan("contract:read");
  const canRead = canReadFixation && canReadContract;
  const fixation = useFixation(fixationId, { enabled: canRead });
  return canRead && fixation.data ? contractPath(fixation.data.contract_id) : null;
}

function FixationOrigin({ fixationId }: { fixationId: string }) {
  const href = useFixationContractHref(fixationId);
  const label = titleOriginLabel("fixation");
  return href ? <TextLink href={href}>{label}</TextLink> : <>{label}</>;
}

export function BrokerageContractLink({ brokerageId }: { brokerageId: string | null }) {
  const canReadCommissions = useCan("commission:read");
  const canReadContract = useCan("contract:read");
  const canRead = canReadCommissions && canReadContract && brokerageId !== null;
  const commissions = useCommissions({ brokerage_id: brokerageId ?? undefined, per_page: 1 }, { enabled: canRead });
  const contractId = canRead ? commissions.data?.data[0]?.contract_id : undefined;
  if (!contractId) return null;
  return (
    <Link href={contractPath(contractId)} className="font-medium">
      Ver o contrato
    </Link>
  );
}

export function TitleOrigin({ title, withFixation = false }: { title: TitleOriginOf; withFixation?: boolean }) {
  const canRead = useCan(ORIGIN_READ_PERMISSIONS[title.origin] ?? "none:read");
  const label = titleOriginLabel(title.origin);
  if (title.origin === "fixation") {
    return withFixation && title.origin_id ? <FixationOrigin fixationId={title.origin_id} /> : <>{label}</>;
  }
  const href = titleOriginPath(title);
  if (!href || !canRead) return <>{label}</>;
  return <TextLink href={href}>{label}</TextLink>;
}

export function useOriginHref(title: TitleOriginOf): string | null {
  const canRead = useCan(ORIGIN_READ_PERMISSIONS[title.origin] ?? "none:read");
  const href = titleOriginPath(title);
  return canRead ? href : null;
}
