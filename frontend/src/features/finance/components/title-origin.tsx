"use client";

import { useCan } from "@/lib/account/active-company-context";

import { useFixation } from "../api/fixations";
import { titleOriginLabel } from "../lib/labels";
import { ORIGIN_READ_PERMISSIONS, contractPath, originPath } from "../lib/paths";
import { TextLink } from "@/components/shared/text-link";

type OriginOf = { origin: string; origin_id: string | null };

function FixationOrigin({ fixationId }: { fixationId: string }) {
  const canReadFixation = useCan("fixation:read");
  const canReadContract = useCan("contract:read");
  const canRead = canReadFixation && canReadContract;
  const fixation = useFixation(fixationId, { enabled: canRead });
  const label = titleOriginLabel("fixation");
  if (!canRead || !fixation.data) return <>{label}</>;
  return <TextLink href={contractPath(fixation.data.contract_id)}>{label}</TextLink>;
}

export function TitleOrigin({ title, withFixation = false }: { title: OriginOf; withFixation?: boolean }) {
  const canRead = useCan(ORIGIN_READ_PERMISSIONS[title.origin] ?? "none:read");
  const label = titleOriginLabel(title.origin);
  if (title.origin === "fixation") {
    return withFixation && title.origin_id ? <FixationOrigin fixationId={title.origin_id} /> : <>{label}</>;
  }
  const href = originPath(title.origin, title.origin_id);
  if (!href || !canRead) return <>{label}</>;
  return <TextLink href={href}>{label}</TextLink>;
}

export function useOriginHref(title: OriginOf): string | null {
  const canRead = useCan(ORIGIN_READ_PERMISSIONS[title.origin] ?? "none:read");
  const href = originPath(title.origin, title.origin_id);
  return canRead ? href : null;
}
