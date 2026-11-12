"use client";

import { TriangleAlert } from "lucide-react";
import Link from "next/link";

import { Button } from "@/components/ui/button";
import { useCan } from "@/lib/account/active-company-context";

import { useIncompletePartnersCount } from "../api/partners";
import {
  PARTNER_INCOMPLETE_TEXTS,
  incompleteCardText,
  incompletePartnersPath,
} from "./partner-labels";

export function IncompletePartnersCard() {
  const canRead = useCan("partner:read");
  const count = useIncompletePartnersCount(canRead);
  const total = count.data;
  if (!canRead || total === undefined || total <= 0) return null;
  return (
    <section aria-labelledby="incomplete-partners-title" className="flex flex-col gap-2 rounded-lg border bg-card p-4">
      <h3 id="incomplete-partners-title" className="font-medium">
        {PARTNER_INCOMPLETE_TEXTS.cardTitle}
      </h3>
      <p className="flex items-center gap-2 text-sm">
        <TriangleAlert aria-hidden="true" className="size-4 text-warning" />
        {incompleteCardText(total)}
      </p>
      <Button asChild variant="link" className="self-start max-md:h-11">
        <Link href={incompletePartnersPath()}>{PARTNER_INCOMPLETE_TEXTS.cardLink}</Link>
      </Button>
    </section>
  );
}
