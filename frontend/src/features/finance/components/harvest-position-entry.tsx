"use client";

import { useRouter, useSearchParams } from "next/navigation";
import { useEffect } from "react";

import { LoadingState } from "@/components/shared/loading-state";
import { useActiveCompany, useCan } from "@/lib/account/active-company-context";

import { HARVESTS_PATH, harvestPath } from "../lib/paths";
import { FarmHarvestPositionPage } from "./farm-harvest-position-page";

const HARVEST_ID = /^[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12}$/i;

function MerchantHarvests() {
  const router = useRouter();
  const canReadHarvests = useCan("harvest:read");
  const harvestId = useSearchParams().get("safra") ?? "";
  const href = canReadHarvests && HARVEST_ID.test(harvestId) ? harvestPath(harvestId) : HARVESTS_PATH;

  useEffect(() => router.replace(href), [href, router]);

  return <LoadingState rows={6} />;
}

export function HarvestPositionEntry() {
  const kind = useActiveCompany()?.company.kind;
  if (kind === undefined) return null;
  return kind === "farm" ? <FarmHarvestPositionPage /> : <MerchantHarvests />;
}
