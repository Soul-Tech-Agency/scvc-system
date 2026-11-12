"use client";

import { TriangleAlert } from "lucide-react";

import { Alert, AlertAction, AlertTitle } from "@/components/ui/alert";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { useCan } from "@/lib/account/active-company-context";
import type { Partner } from "@/lib/records/partners";

import { ADD_PHONE_LABEL } from "./partner-phones-field";
import {
  PARTNER_INCOMPLETE_TEXTS,
  missingFieldsTitle,
} from "./partner-labels";

export function IncompleteBadge() {
  return (
    <Badge variant="warning">
      <TriangleAlert aria-hidden="true" data-icon="inline-start" />
      {PARTNER_INCOMPLETE_TEXTS.badge}
    </Badge>
  );
}

export function MissingFieldsBanner({
  partner,
  onComplete,
}: {
  partner: Partner;
  onComplete: () => void;
}) {
  const canUpdate = useCan("partner:update");
  if (!partner.incomplete) return null;
  return (
    <Alert variant="warning" role="status" className="mb-6">
      <TriangleAlert aria-hidden="true" />
      <AlertTitle>{missingFieldsTitle(partner.missing_fields)}</AlertTitle>
      {canUpdate ? (
        <AlertAction className="max-md:static max-md:col-span-2 max-md:mt-2">
          <Button type="button" variant="outline" size="sm" className="max-md:h-11 max-md:w-full" onClick={onComplete}>
            {PARTNER_INCOMPLETE_TEXTS.complete}
          </Button>
        </AlertAction>
      ) : null}
    </Alert>
  );
}

export function focusFirstMissing(partner: Partner, root: HTMLElement | null): void {
  const first = partner.missing_fields[0];
  if (!root || !first) return;
  const target =
    first === "document"
      ? root.querySelector<HTMLElement>('input[name="document"]')
      : Array.from(root.querySelectorAll<HTMLElement>("button")).find(
          (button) => button.textContent?.trim() === ADD_PHONE_LABEL,
        );
  if (!target) return;
  const reduce = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
  target.scrollIntoView({ behavior: reduce ? "auto" : "smooth", block: "center" });
  target.focus();
}
