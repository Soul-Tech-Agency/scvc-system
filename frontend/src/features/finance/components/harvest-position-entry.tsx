"use client";

import { useActiveCompany } from "@/lib/account/active-company-context";

import { FarmHarvestPositionPage } from "./farm-harvest-position-page";
import { HarvestPositionPage } from "./harvest-position-page";

export function HarvestPositionEntry() {
  const kind = useActiveCompany()?.company.kind;
  return kind === "farm" ? <FarmHarvestPositionPage /> : <HarvestPositionPage />;
}
