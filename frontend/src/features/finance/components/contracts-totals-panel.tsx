"use client";

import { ChevronDown, ChevronUp, CircleAlert } from "lucide-react";
import Link from "next/link";
import { useId, useRef, useState } from "react";

import { ForbiddenState } from "@/components/shared/forbidden-state";
import { Button } from "@/components/ui/button";
import { Collapsible, CollapsibleContent, CollapsibleTrigger } from "@/components/ui/collapsible";
import { Skeleton } from "@/components/ui/skeleton";
import { useActiveCompany, useCan } from "@/lib/account/active-company-context";
import { useMediaQuery } from "@/lib/use-media-query";
import { formatQuantity } from "@/lib/units";
import { cn } from "@/lib/utils";

import { useContractsTotals, type TotalsGroup } from "../api/contracts-totals";
import type { ContractsTotalsParams } from "../api/keys";
import { TOTALS_TEXTS, harvestLabel, isRemovedName, productLabel, productLine, totalsSummary } from "../lib/contracts-totals";
import { isForbidden } from "../lib/page-errors";
import { harvestPositionPath } from "../lib/paths";
import { ProductBlock } from "./contracts-totals-product";

function GroupBlock({
  group,
  defaultOpen,
  farm,
  statusOpen,
  canSeePosition,
}: {
  group: TotalsGroup;
  defaultOpen: boolean;
  farm: boolean;
  statusOpen: boolean;
  canSeePosition: boolean;
}) {
  return (
    <Collapsible defaultOpen={defaultOpen} className="flex flex-col gap-3">
      <h3 className="text-base font-semibold">
        <CollapsibleTrigger asChild>
          <Button
            type="button"
            variant="ghost"
            className="group h-auto min-h-11 w-full md:h-auto items-start justify-start gap-2 whitespace-normal px-2 py-2 text-left"
          >
            <ChevronDown
              aria-hidden="true"
              className="mt-1 size-4 shrink-0 transition-transform group-data-[state=open]:rotate-180"
            />
            <span className="flex min-w-0 flex-col items-start gap-1">
              <span className={cn("text-base font-semibold", isRemovedName(group.harvest_name) && "text-muted-foreground")}>
                {harvestLabel(group.harvest_name)}
              </span>
              <span className="flex flex-col gap-0.5 text-sm font-normal text-muted-foreground group-data-[state=open]:hidden">
                {group.products.map((product) => (
                  <span key={product.product_id}>{`${productLabel(product.product_name)}: ${productLine(product, statusOpen)}`}</span>
                ))}
              </span>
            </span>
          </Button>
        </CollapsibleTrigger>
      </h3>
      <CollapsibleContent className="flex flex-col gap-6 pl-2 md:pl-6">
        {farm && canSeePosition && !isRemovedName(group.harvest_name) ? (
          <Button asChild variant="link" className="h-auto w-fit p-0 max-md:min-h-11">
            <Link href={harvestPositionPath(group.harvest_id)}>{TOTALS_TEXTS.positionLink}</Link>
          </Button>
        ) : null}
        {group.products.map((product) => (
          <ProductBlock
            key={product.product_id}
            product={product}
            harvest={harvestLabel(group.harvest_name)}
            farm={farm}
            statusOpen={statusOpen}
          />
        ))}
      </CollapsibleContent>
    </Collapsible>
  );
}

function emptyTotalsLines(params: ContractsTotalsParams, farm: boolean): { heading: string; figures: string } {
  const parts = [`${TOTALS_TEXTS.sale} ${formatQuantity(0, "sc")}`];
  if (!farm && params.kind !== "sale") parts.push(`${TOTALS_TEXTS.purchase} ${formatQuantity(0, "sc")}`);
  if (params.kind === "purchase") parts.splice(0, 1);
  return {
    heading: params.status === "closed" ? TOTALS_TEXTS.noneClosed : TOTALS_TEXTS.none,
    figures: parts.join(" · "),
  };
}

function EmptyTotals({ params, farm }: { params: ContractsTotalsParams; farm: boolean }) {
  const { heading, figures } = emptyTotalsLines(params, farm);
  return (
    <div className="flex flex-col gap-1 text-sm">
      <p className="text-muted-foreground">{heading}</p>
      {figures ? <p className="tabular-nums">{figures}</p> : null}
    </div>
  );
}

export function ContractsTotalsPanel({ params }: { params: ContractsTotalsParams }) {
  const company = useActiveCompany();
  const canSeePosition = useCan("finance_report:read");
  const totals = useContractsTotals(params);
  const [open, setOpen] = useState(false);
  const headingId = useId();
  const summaryId = useId();
  const isDesktop = useMediaQuery("(min-width: 768px)", true);
  const contentId = useId();
  const farm = (totals.data?.company_kind ?? company?.company.kind) === "farm";
  const busy = totals.isFetching && !totals.isPending;

  const trigger = useRef<HTMLButtonElement>(null);
  const retry = () => {
    void totals.refetch().then((result) => {
      if (result.isSuccess) window.setTimeout(() => trigger.current?.focus(), 0);
    });
  };

  if (isForbidden(totals.error)) return <ForbiddenState />;

  const failed = totals.isError || (!totals.isPending && !totals.data);
  const groups = totals.data?.groups ?? [];
  const summary = totals.data ? summaryOf(params, groups, farm, !isDesktop) : "";

  let content;
  if (totals.isPending) {
    content = (
      <div role="status" aria-label={TOTALS_TEXTS.loading} className="flex flex-col gap-3">
        <Skeleton className="h-6 w-48" />
        <Skeleton className="h-40 w-full" />
      </div>
    );
  } else if (groups.length === 0) {
    content = <EmptyTotals params={params} farm={farm} />;
  } else {
    content = (
      <div className="flex flex-col gap-4">
        {groups.map((group, index) => (
          <GroupBlock
            key={group.harvest_id}
            group={group}
            defaultOpen={index === 0}
            farm={farm}
            statusOpen={params.status === "open"}
            canSeePosition={canSeePosition}
          />
        ))}
        <p className="text-sm text-muted-foreground">{TOTALS_TEXTS.grossNote}</p>
      </div>
    );
  }

  return (
    <section
      aria-labelledby={headingId}
      aria-busy={busy}
      className={cn("mb-4 rounded-md border bg-card px-4", busy && "opacity-60")}
    >
      <Collapsible open={open && !failed} onOpenChange={setOpen}>
        <div className="flex min-h-11 flex-wrap items-center gap-x-3 gap-y-1 py-1">
          <h2 id={headingId} className="text-sm font-medium">
            {TOTALS_TEXTS.title}
          </h2>
          {failed ? (
            <p className="flex items-center gap-1.5 text-sm text-destructive max-md:order-last max-md:basis-full">
              <CircleAlert aria-hidden="true" className="size-4 shrink-0" />
              {TOTALS_TEXTS.error}
            </p>
          ) : totals.isPending ? (
            <Skeleton className="h-4 w-56 max-w-full" />
          ) : open ? null : (
            <p id={summaryId} title={summary} className="min-w-0 flex-1 truncate text-sm tabular-nums text-muted-foreground max-md:order-last max-md:basis-full max-md:line-clamp-2 max-md:whitespace-normal">
              {summary}
            </p>
          )}
          {failed ? (
            <Button
              type="button"
              variant="outline"
              size="sm"
              className="ml-auto max-md:h-11"
              disabled={totals.isFetching}
              onClick={retry}
            >
              {totals.isFetching ? "Tentando…" : TOTALS_TEXTS.retry}
            </Button>
          ) : (
            <CollapsibleTrigger asChild>
              <Button
                ref={trigger}
                type="button"
                variant="ghost"
                size="sm"
                className="ml-auto max-md:h-11"
                aria-label={open ? TOTALS_TEXTS.hideLabel : TOTALS_TEXTS.showLabel}
                aria-controls={contentId}
                aria-describedby={!open && summary ? summaryId : undefined}
              >
                {open ? TOTALS_TEXTS.hide : TOTALS_TEXTS.show}
                {open ? <ChevronUp aria-hidden="true" /> : <ChevronDown aria-hidden="true" />}
              </Button>
            </CollapsibleTrigger>
          )}
        </div>
        <CollapsibleContent id={contentId} forceMount hidden={!open || failed} className="flex flex-col gap-3 pb-4">
          <p className="text-sm text-muted-foreground">{farm ? TOTALS_TEXTS.farmHelper : TOTALS_TEXTS.helper}</p>
          {content}
        </CollapsibleContent>
      </Collapsible>
    </section>
  );
}

function summaryOf(params: ContractsTotalsParams, groups: TotalsGroup[], farm: boolean, situationFirst: boolean): string {
  if (groups.length === 0) {
    const { heading, figures } = emptyTotalsLines(params, farm);
    return figures ? `${heading} · ${figures}` : heading;
  }
  return totalsSummary(groups, !params.product_id, situationFirst, params.status === "open");
}
