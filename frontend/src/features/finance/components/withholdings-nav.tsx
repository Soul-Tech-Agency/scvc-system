"use client";

import { SectionNav } from "@/components/shared/section-nav";
import { useCan } from "@/lib/account/active-company-context";

import { WITHHOLDING_PATHS } from "../lib/paths";

export const WITHHOLDINGS_NAV_TEXTS = {
  label: "Impostos retidos",
  withholdings: "Retenções",
  taxes: "Impostos cadastrados",
};

const LINKS = [
  { href: WITHHOLDING_PATHS.list, label: WITHHOLDINGS_NAV_TEXTS.withholdings },
  { href: WITHHOLDING_PATHS.taxes, label: WITHHOLDINGS_NAV_TEXTS.taxes },
] as const;

export function WithholdingsNav() {
  const canSeeWithholdings = useCan("purchase:read");
  const canSeeTaxes = useCan("withholding_tax:read");
  if (!canSeeWithholdings || !canSeeTaxes) return null;
  return <SectionNav label={WITHHOLDINGS_NAV_TEXTS.label} links={LINKS} />;
}
