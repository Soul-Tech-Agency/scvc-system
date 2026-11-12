"use client";

import { TriangleAlert } from "lucide-react";
import Link from "next/link";

import { Button } from "@/components/ui/button";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import { useCan } from "@/lib/account/active-company-context";

import { useIncompletePartnersCount } from "../api/partners";
import {
  PARTNER_INCOMPLETE_TEXTS,
  incompleteCardText,
  incompletePartnersPath,
} from "./partner-labels";

const TITLE_ID = "incomplete-partners-title";

export function IncompletePartnersCard() {
  const canRead = useCan("partner:read");
  const count = useIncompletePartnersCount(canRead);
  const total = count.data;
  if (!canRead || total === undefined || total <= 0) return null;
  return (
    <Card role="region" aria-labelledby={TITLE_ID}>
      <CardHeader>
        <CardTitle id={TITLE_ID} role="heading" aria-level={3}>
          {PARTNER_INCOMPLETE_TEXTS.cardTitle}
        </CardTitle>
      </CardHeader>
      <CardContent className="flex flex-col gap-2">
        <p className="flex items-center gap-2 text-sm">
          <TriangleAlert aria-hidden="true" className="size-4 text-warning" />
          {incompleteCardText(total)}
        </p>
        <Button asChild variant="link" className="self-start max-md:h-11">
          <Link href={incompletePartnersPath()}>{PARTNER_INCOMPLETE_TEXTS.cardLink}</Link>
        </Button>
      </CardContent>
    </Card>
  );
}
