"use client";

import { ChevronDown } from "lucide-react";
import Link from "next/link";

import { ErrorAlert } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { Button } from "@/components/ui/button";
import { Collapsible, CollapsibleContent, CollapsibleTrigger } from "@/components/ui/collapsible";
import { Skeleton } from "@/components/ui/skeleton";
import { useActiveCompany, useCan } from "@/lib/account/active-company-context";
import { formatQuantity } from "@/lib/units";
import { cn } from "@/lib/utils";

import { useContractsTotals, type TotalsGroup } from "../api/contracts-totals";
import type { ContractsTotalsParams } from "../api/keys";
import { TOTALS_TEXTS, harvestLabel, isRemovedName, productLabel, productSummary } from "../lib/contracts-totals";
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
                  <span key={product.product_id}>{`${productLabel(product.product_name)}: ${productSummary(product)}`}</span>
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

function EmptyTotals({ params, farm }: { params: ContractsTotalsParams; farm: boolean }) {
  const parts = [`${TOTALS_TEXTS.sale} ${formatQuantity(0, "sc")}`];
  if (!farm && params.kind !== "sale") parts.push(`${TOTALS_TEXTS.purchase} ${formatQuantity(0, "sc")}`);
  if (params.kind === "purchase") parts.splice(0, 1);
  return (
    <div className="flex flex-col gap-1 text-sm">
      <p className="text-muted-foreground">
        {params.status === "closed" ? TOTALS_TEXTS.noneClosed : TOTALS_TEXTS.none}
      </p>
      <p className="tabular-nums">{parts.join(" · ")}</p>
    </div>
  );
}

export function ContractsTotalsPanel({ params }: { params: ContractsTotalsParams }) {
  const company = useActiveCompany();
  const canSeePosition = useCan("finance_report:read");
  const totals = useContractsTotals(params);
  const farm = (totals.data?.company_kind ?? company?.company.kind) === "farm";
  const busy = totals.isFetching && !totals.isPending;

  if (isForbidden(totals.error)) return <ForbiddenState />;

  let body;
  if (totals.isPending) {
    body = (
      <div role="status" aria-label={TOTALS_TEXTS.loading} className="flex flex-col gap-3">
        <Skeleton className="h-6 w-48" />
        <Skeleton className="h-40 w-full" />
      </div>
    );
  } else if (totals.isError || !totals.data) {
    body = <ErrorAlert message={TOTALS_TEXTS.error} onRetry={() => void totals.refetch()} />;
  } else if (totals.data.groups.length === 0) {
    body = <EmptyTotals params={params} farm={farm} />;
  } else {
    body = (
      <div className="flex flex-col gap-4">
        {totals.data.groups.map((group, index) => (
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
      aria-labelledby="totais-dos-contratos"
      aria-busy={busy}
      className={cn("mb-6 flex flex-col gap-3", busy && "opacity-60")}
    >
      <div className="flex flex-col gap-1">
        <h2 id="totais-dos-contratos" className="text-lg font-semibold">
          {TOTALS_TEXTS.title}
        </h2>
        <p className="text-sm text-muted-foreground">{farm ? TOTALS_TEXTS.farmHelper : TOTALS_TEXTS.helper}</p>
      </div>
      {body}
    </section>
  );
}
