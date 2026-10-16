"use client";

import { useRouter } from "next/navigation";
import { useEffect } from "react";

import { ForbiddenState } from "@/components/shared/forbidden-state";
import { LoadingState } from "@/components/shared/loading-state";
import { useCan } from "@/lib/account/active-company-context";

import { DISCOUNT_CODES_PATH, PARTICIPANT_CODES_PATH, PRODUCT_CODES_PATH } from "../lib/labels";

export function useFirstCodesPath(): string | null {
  const canParticipants = useCan("participant_alias:read");
  const canProducts = useCan("product_alias:read");
  const canDiscounts = useCan("discount_alias:read");
  if (canParticipants) return PARTICIPANT_CODES_PATH;
  if (canProducts) return PRODUCT_CODES_PATH;
  if (canDiscounts) return DISCOUNT_CODES_PATH;
  return null;
}

export function CodesRedirect() {
  const router = useRouter();
  const target = useFirstCodesPath();

  useEffect(() => {
    if (target) router.replace(target);
  }, [target, router]);

  return target ? <LoadingState /> : <ForbiddenState />;
}
