"use client";

import Link from "next/link";

import { useCan } from "@/lib/account/active-company-context";

import { useCommissions } from "../api/commissions";
import { useFixation } from "../api/fixations";
import { useStatement } from "../service-contracts/api/service-contracts";
import { useShortfallCharge } from "../service-contracts/api/shortfall-charges";
import { serviceContractPath, statementPath } from "../service-contracts/lib/names";
import { originWords, titleOriginLabel } from "../lib/labels";
import { ORIGIN_READ_PERMISSIONS, contractPath, titleOriginPath, type TitleOriginOf } from "../lib/paths";
import { TextLink } from "@/components/shared/text-link";

function useFixationContractHref(fixationId: string | null): string | null {
  const canReadFixation = useCan("fixation:read");
  const canReadContract = useCan("contract:read");
  const canRead = canReadFixation && canReadContract;
  const fixation = useFixation(fixationId, { enabled: canRead });
  return canRead && fixation.data ? contractPath(fixation.data.contract_id) : null;
}

function useServiceOriginHref({ origin, origin_id }: TitleOriginOf): string | null {
  const canReadStatements = useCan("service_statement:read");
  const canReadCharges = useCan("withdrawal:read");
  const canReadContracts = useCan("service_contract:read");
  const statementId = origin === "service_statement" && canReadStatements ? origin_id : null;
  const chargeId = origin === "waiver_shortfall_charge" && canReadCharges && canReadContracts ? origin_id : null;
  const statement = useStatement(statementId ?? "", { enabled: statementId !== null });
  const charge = useShortfallCharge(chargeId ?? "", { enabled: chargeId !== null });
  if (statementId && statement.data) return statementPath(statement.data.service_contract_id, statementId);
  if (chargeId && charge.data) return serviceContractPath(charge.data.service_contract_id);
  return null;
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

export function OriginLink({ title }: { title: TitleOriginOf }) {
  const originHref = useOriginHref(title);
  const contractHref = useFixationContractHref(title.origin === "fixation" ? title.origin_id : null);
  const serviceHref = useServiceOriginHref(title);
  const href = originHref ?? contractHref ?? serviceHref;
  if (!href) return null;
  return (
    <Link href={href} className="font-medium">
      {`Ver ${originWords(title.origin).definite}`}
    </Link>
  );
}

export function useOriginHref(title: TitleOriginOf): string | null {
  const canRead = useCan(ORIGIN_READ_PERMISSIONS[title.origin] ?? "none:read");
  const href = titleOriginPath(title);
  return canRead ? href : null;
}
