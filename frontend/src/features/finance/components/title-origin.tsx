"use client";

import { useCan } from "@/lib/account/active-company-context";

import { useFixation } from "../api/fixations";
import { titleOriginLabel } from "../lib/labels";
import { ORIGIN_READ_PERMISSIONS, contractPath, titleOriginPath, type TitleOriginOf } from "../lib/paths";
import { TextLink } from "@/components/shared/text-link";

function FixationOrigin({ fixationId }: { fixationId: string }) {
  const canReadFixation = useCan("fixation:read");
  const canReadContract = useCan("contract:read");
  const canRead = canReadFixation && canReadContract;
  const fixation = useFixation(fixationId, { enabled: canRead });
  const label = titleOriginLabel("fixation");
  if (!canRead || !fixation.data) return <>{label}</>;
  return <TextLink href={contractPath(fixation.data.contract_id)}>{label}</TextLink>;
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
