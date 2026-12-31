"use client";

import { useState } from "react";

import { DateTime, Money } from "@/components/shared/formatted-values";
import { TextLink } from "@/components/shared/text-link";
import { useCan } from "@/lib/account/active-company-context";
import { todayInBrasilia } from "@/lib/period";

import type { Purchase } from "../api/purchases";
import { usePurchaseWithholdings, type WithheldAmount } from "../api/withholdings";
import { titleHref } from "../lib/paths";
import { SPLIT_GUIDE_TEXTS, isOnSeveralGuides } from "../lib/withholding-guides";
import { TitleBadges } from "./finance-badges";

function GuideLine({ row, today }: { row: WithheldAmount; today: string }) {
  const canReadTitles = useCan("title:read");
  const name = `${row.tax_name}, guia ${row.title_number ?? 1}`;
  const overdue =
    (row.title_status === "open" || row.title_status === "partial") && row.due_on !== null && row.due_on < today;
  return (
    <li className="flex flex-wrap items-center gap-x-2 gap-y-1">
      {canReadTitles && row.title_id ? (
        <TextLink
          href={titleHref(row.title_id, "payable")}
          className="inline-flex min-h-11 items-center text-current underline md:min-h-0"
        >
          {name}
        </TextLink>
      ) : (
        <span>{name}</span>
      )}
      <Money value={row.amount} />
      {row.due_on ? (
        <span className="whitespace-nowrap">
          {"vence "}
          <DateTime value={row.due_on} format="date" />
        </span>
      ) : null}
      {row.title_status ? (
        <TitleBadges
          status={row.title_status}
          overdue={overdue}
          difference={row.title_difference}
          kind="payable"
        />
      ) : null}
    </li>
  );
}

export function usePurchaseTaxGuides(purchase: Purchase) {
  const withheld = usePurchaseWithholdings(
    {
      page: 1,
      per_page: 100,
      from: purchase.purchased_on,
      to: purchase.purchased_on,
      period: "purchased_on",
      producer_id: purchase.producer_id,
    },
    {
      enabled:
        purchase.status !== "pending" &&
        purchase.withholdings.some((withholding) => withholding.status !== "canceled"),
    },
  );
  const rows = (withheld.data?.data ?? []).filter((row) => row.purchase_id === purchase.id);
  return {
    split: rows.filter((row) => isOnSeveralGuides(row, rows)),
    paid: rows.filter((row) => row.title_status === "partial" || row.title_status === "settled"),
  };
}

export function TaxGuides({ split }: { split: readonly WithheldAmount[] }) {
  const [today] = useState(() => todayInBrasilia());
  return (
    <>
      <p>{SPLIT_GUIDE_TEXTS.why}</p>
      <ul aria-label={SPLIT_GUIDE_TEXTS.title} className="flex flex-col gap-1">
        {split.map((row) => (
          <GuideLine key={`${row.tax_id}-${row.title_id}`} row={row} today={today} />
        ))}
      </ul>
    </>
  );
}
