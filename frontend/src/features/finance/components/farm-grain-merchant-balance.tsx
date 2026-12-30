"use client";

import type { UseQueryResult } from "@tanstack/react-query";
import { TriangleAlert } from "lucide-react";
import type { ReactNode } from "react";

import { ErrorAlert } from "@/components/shared/error-state";
import { Quantity } from "@/components/shared/formatted-values";
import { StatusBadge } from "@/components/shared/status-badge";
import { Skeleton } from "@/components/ui/skeleton";
import { useIsOwner } from "@/lib/account/active-company-context";
import { gramsToSacaHundredths, isQuantityTooLarge } from "@/lib/units";

import type { GrainMerchantBalance, GrainMerchantBalances } from "../api/farm-position";
import {
  FARM_BALANCE_TEXTS,
  merchantHarvestText,
  noAccessText,
  noMatchingHarvestText,
  singleHarvestText,
} from "../lib/farm-balance-texts";
import { isForbidden } from "../lib/page-errors";

function readsNegative(grams: number): boolean {
  return grams < 0 && (isQuantityTooLarge(grams) || gramsToSacaHundredths(grams) < 0);
}

function Sacks({ grams }: { grams: number }) {
  const negative = readsNegative(grams);
  return (
    <span className="whitespace-nowrap">
      {negative ? <span className="sr-only">{FARM_BALANCE_TEXTS.negativeHidden} </span> : null}
      <Quantity value={grams} unit="sc" abbr className={negative ? "text-destructive" : undefined} />
      <span className="sr-only"> sacas</span>
    </span>
  );
}

function Detail({ line }: { line: GrainMerchantBalance }) {
  if (line.status === "forbidden") return <p>{noAccessText(line.grain_merchant.name)}</p>;
  if (line.status === "partner_removed") return <p>{FARM_BALANCE_TEXTS.partnerRemoved}</p>;
  if (line.status === "no_matching_harvest") return <p>{noMatchingHarvestText(line.grain_merchant.name)}</p>;
  const [first, ...others] = line.harvests;
  if (!first) return null;
  if (others.length === 0) return <p>{singleHarvestText(first)}</p>;
  return (
    <>
      <p>{FARM_BALANCE_TEXTS.harvestsOf}</p>
      <ul className="flex flex-col gap-1 pl-3">
        {line.harvests.map((harvest, position) => (
          <li key={position} className="flex flex-wrap justify-between gap-x-3">
            <span className="min-w-0 wrap-anywhere">{merchantHarvestText(harvest)}</span>
            <Sacks grams={harvest.quantity} />
          </li>
        ))}
      </ul>
    </>
  );
}

function BalanceLines({ lines, total }: { lines: readonly GrainMerchantBalance[]; total: number }) {
  const withNumber = lines.filter((line) => line.quantity !== null).length;
  const partial = withNumber < lines.length;
  return (
    <div className="surface px-4">
      <ul className="flex flex-col divide-y">
        {lines.map((line) => (
          <li key={line.link_id} className="flex flex-col gap-1 py-3">
            <div className="flex flex-wrap justify-between gap-x-3">
              <span className="min-w-0 font-medium wrap-anywhere">{line.grain_merchant.name}</span>
              {line.quantity === null ? null : <Sacks grams={line.quantity} />}
            </div>
            <div className="flex flex-col gap-1 text-sm wrap-anywhere text-muted-foreground">
              <Detail line={line} />
            </div>
            {line.quantity !== null && readsNegative(line.quantity) ? (
              <div className="flex flex-col items-start gap-1 text-sm">
                <StatusBadge variant="warning" icon={TriangleAlert} label={FARM_BALANCE_TEXTS.negative} />
                <p>{FARM_BALANCE_TEXTS.negativeNote}</p>
              </div>
            ) : null}
          </li>
        ))}
      </ul>
      {lines.length > 1 && withNumber > 0 ? (
        <div className="flex flex-col gap-1 border-t py-3">
          <p className="flex flex-wrap justify-between gap-x-3 font-semibold">
            <span>{partial ? FARM_BALANCE_TEXTS.partialTotal : FARM_BALANCE_TEXTS.total} </span>
            <Sacks grams={total} />
          </p>
          {partial ? <p className="text-sm text-muted-foreground">{FARM_BALANCE_TEXTS.partialTotalNote}</p> : null}
        </div>
      ) : null}
    </div>
  );
}

export function FarmGrainMerchantBalance({
  balance,
  canRead,
}: {
  balance: UseQueryResult<GrainMerchantBalances>;
  canRead: boolean;
}) {
  const isOwner = useIsOwner();
  const description = <p className="text-sm text-muted-foreground">{FARM_BALANCE_TEXTS.description}</p>;

  let content: ReactNode;
  if (!canRead || isForbidden(balance.error)) {
    content = <p className="text-sm text-muted-foreground">{FARM_BALANCE_TEXTS.noPermission}</p>;
  } else if (balance.error) {
    content = <ErrorAlert message={FARM_BALANCE_TEXTS.error} onRetry={() => void balance.refetch()} />;
  } else if (!balance.data) {
    if (!isOwner && balance.errorUpdateCount === 0) return null;
    content = (
      <>
        {description}
        <Skeleton aria-hidden="true" className="h-16 rounded-lg" />
      </>
    );
  } else if (balance.data.lines.length === 0) {
    if (!isOwner) return null;
    content = (
      <div className="flex flex-col gap-1 text-sm text-muted-foreground">
        <p>{FARM_BALANCE_TEXTS.noLink}</p>
        <p>{FARM_BALANCE_TEXTS.noLinkHelp}</p>
      </div>
    );
  } else {
    const lines = balance.data.lines.filter((line) => line.status !== "document_mismatch");
    if (lines.length === 0) return null;
    content = (
      <>
        {description}
        <BalanceLines lines={lines} total={balance.data.quantity} />
      </>
    );
  }

  return (
    <section aria-labelledby="grain-merchant-balance" className="flex flex-col gap-3">
      <h2 id="grain-merchant-balance" className="text-lg font-semibold">
        {FARM_BALANCE_TEXTS.title}
      </h2>
      {content}
    </section>
  );
}
