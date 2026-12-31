"use client";

import { Receipt } from "lucide-react";
import Link from "next/link";

import { DocumentTitle } from "@/components/shared/document-title";
import { EmptyState } from "@/components/shared/empty-state";
import { ErrorAlert } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { Money, Quantity } from "@/components/shared/formatted-values";
import { NotFoundState } from "@/components/shared/not-found-state";
import { PageBreadcrumb } from "@/components/shared/page-breadcrumb";
import { PageHeader } from "@/components/shared/page-header";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import {
  Table,
  TableBody,
  TableCell,
  TableFooter,
  TableHead,
  TableHeader,
  TableRow,
} from "@/components/ui/table";
import { useActiveCompany, useCan, useCanAll, useCanAny } from "@/lib/account/active-company-context";
import { errorMessage } from "@/lib/api/api-error";
import { formatCalendarPeriod } from "@/lib/formatters";
import { REGISTER_APPLICATION, REGISTER_MOVEMENT } from "@/lib/permissions";
import { productCategoryText } from "@/lib/product-categories";
import { harvestText } from "@/lib/records/harvests";
import { productUnitSymbol } from "@/lib/units";
import { useMediaQuery } from "@/lib/use-media-query";

import { useHarvest, useHarvestCosts, type HarvestCostItem } from "../api/harvests";
import { NEW_APPLICATION_PATH } from "../lib/application-only";
import { isForbidden, isNotFound } from "../lib/page-errors";
import { withQuery } from "../lib/stock-params";
import { TextLink } from "@/components/shared/text-link";

const LIST_PATH = "/estoque/safras";
const COMPARISON_PATH = "/lavoura/comparacao";
const REMOVED_PRODUCT = "Produto removido";
const COSTS_NOTE =
  "Saídas e perdas marcadas como usadas nesta safra, menos os estornos. O custo de cada uma é o custo médio do produto na hora em que saiu do estoque.";
const FARM_COSTS_NOTE = "As aplicações nos talhões entram aqui; as canceladas não.";
const EMPTY_TEXT =
  "Quando você registrar uma saída ou uma perda de insumo dizendo que foi usado nesta safra, o custo aparece aqui.";
const FARM_EMPTY_TEXT =
  "Quando você registrar uma aplicação no talhão, ou uma saída ou perda de outro insumo dizendo que foi usado nesta safra, o custo aparece aqui.";

function usageHref(harvestId: string) {
  return withQuery("/estoque/movimentos/novo", { tipo: "exit", usada_na_safra: harvestId });
}

function ProductCell({ item, harvestId }: { item: HarvestCostItem; harvestId: string }) {
  const canSeeMovements = useCan("movement:read");
  const name = item.product_name ?? REMOVED_PRODUCT;
  const details = productCategoryText(item.category, item.subcategory);
  return (
    <span className="flex flex-col">
      {canSeeMovements ? (
        <TextLink
          href={withQuery("/estoque/movimentos", {
            produto: item.product_id,
            usada_na_safra: harvestId,
          })}
          className="self-start"
        >
          {name}
        </TextLink>
      ) : (
        <span className="font-medium">{name}</span>
      )}
      {details ? <span className="text-sm text-muted-foreground">{details}</span> : null}
    </span>
  );
}

function ItemQuantity({ item }: { item: HarvestCostItem }) {
  const unit = productUnitSymbol(item.unit);
  return unit ? <Quantity value={item.quantity} unit={unit} /> : <span className="tabular-nums">{item.quantity}</span>;
}

function CostsSkeleton() {
  return (
    <div role="status" aria-busy="true" className="flex flex-col gap-4">
      <span className="sr-only">Carregando…</span>
      <Skeleton className="h-4 w-40" />
      <Skeleton className="h-9 w-48" />
      {Array.from({ length: 4 }, (_, index) => (
        <Skeleton key={index} className="h-10 max-md:h-14" />
      ))}
    </div>
  );
}

function CostsTable({
  items,
  total,
  harvestId,
  harvestName,
}: {
  items: HarvestCostItem[];
  total: number;
  harvestId: string;
  harvestName: string;
}) {
  const isDesktop = useMediaQuery("(min-width: 768px)", true);
  if (!isDesktop) {
    return (
      <ul aria-label={`Insumos usados na ${harvestText(harvestName)}`} className="divide-y surface">
        {items.map((item) => (
          <li key={item.product_id} className="flex min-h-14 flex-col gap-1 p-3">
            <ProductCell item={item} harvestId={harvestId} />
            <span className="flex justify-between gap-3 text-sm">
              <ItemQuantity item={item} />
              <Money value={item.cost} />
            </span>
          </li>
        ))}
        <li className="flex min-h-14 items-center justify-between gap-3 p-3 font-semibold">
          <span>Total</span>
          <Money value={total} />
        </li>
      </ul>
    );
  }
  return (
    <div className="surface">
      <Table>
        <caption className="sr-only">{`Insumos usados na ${harvestText(harvestName)}`}</caption>
        <TableHeader>
          <TableRow className="hover:bg-transparent">
            <TableHead scope="col" className="bg-muted px-3 first:rounded-tl-lg">
              Produto
            </TableHead>
            <TableHead scope="col" className="bg-muted px-3 text-right">
              Quantidade usada
            </TableHead>
            <TableHead scope="col" className="bg-muted px-3 text-right last:rounded-tr-lg">
              Custo
            </TableHead>
          </TableRow>
        </TableHeader>
        <TableBody>
          {items.map((item) => (
            <TableRow key={item.product_id} className="hover:bg-accent">
              <TableCell className="px-3 py-2 whitespace-normal">
                <ProductCell item={item} harvestId={harvestId} />
              </TableCell>
              <TableCell className="px-3 py-2 text-right tabular-nums">
                <ItemQuantity item={item} />
              </TableCell>
              <TableCell className="px-3 py-2 text-right tabular-nums">
                <Money value={item.cost} />
              </TableCell>
            </TableRow>
          ))}
        </TableBody>
        <TableFooter>
          <TableRow className="hover:bg-transparent">
            <TableHead scope="row" colSpan={2} className="px-3">
              Total
            </TableHead>
            <TableCell className="px-3 py-2 text-right font-semibold tabular-nums">
              <Money value={total} />
            </TableCell>
          </TableRow>
        </TableFooter>
      </Table>
    </div>
  );
}

function HarvestCosts({ id }: { id: string }) {
  const harvest = useHarvest(id);
  const costs = useHarvestCosts(id);
  const canRegister = useCanAny(REGISTER_MOVEMENT);
  const canApply = useCanAll(REGISTER_APPLICATION);
  const canCompareFields = useCan("field_cost:read");
  const isFarm = useActiveCompany()?.company.kind === "farm";

  if (isForbidden(harvest.error) || isForbidden(costs.error)) return <ForbiddenState />;
  if (isNotFound(harvest.error) || isNotFound(costs.error)) {
    return <NotFoundState listName="safras" listHref={LIST_PATH} />;
  }

  const name = harvest.data?.name ?? null;
  const title = name ? `Custos da ${harvestText(name)}` : "Custos da safra";
  const trail = name
    ? ([
        { label: "Safras", href: LIST_PATH },
        { label: name, href: `${LIST_PATH}/${id}` },
      ] as const)
    : ([{ label: "Safras", href: LIST_PATH }] as const);
  const usage = canRegister ? (
    <Button asChild>
      <Link href={usageHref(id)}>Registrar uso</Link>
    </Button>
  ) : null;

  let content;
  if (harvest.isPending || costs.isPending) {
    content = <CostsSkeleton />;
  } else if (!harvest.data || !costs.data) {
    const failed = harvest.data ? costs : harvest;
    content = <ErrorAlert message={errorMessage(failed.error)} onRetry={() => void failed.refetch()} />;
  } else if (costs.data.items.length === 0) {
    content = (
      <div className="surface">
        <EmptyState
          icon={Receipt}
          title="Nenhum insumo usado nesta safra"
          description={isFarm ? FARM_EMPTY_TEXT : EMPTY_TEXT}
          action={
            isFarm && canApply ? (
              <Button asChild variant="outline">
                <Link href={NEW_APPLICATION_PATH}>Registrar aplicação</Link>
              </Button>
            ) : (
              usage
            )
          }
        />
      </div>
    );
  } else {
    content = (
      <div className="flex flex-col gap-6">
        <dl className="flex flex-col gap-1">
          <dt className="text-sm text-muted-foreground">Total gasto em insumos</dt>
          <dd className="text-2xl font-semibold tabular-nums">
            <Money value={costs.data.total} />
          </dd>
        </dl>
        <div className="flex flex-col gap-2">
          <CostsTable
            items={costs.data.items}
            total={costs.data.total}
            harvestId={id}
            harvestName={harvest.data.name}
          />
          <p className="max-w-prose text-sm text-muted-foreground">
            {isFarm ? `${COSTS_NOTE} ${FARM_COSTS_NOTE}` : COSTS_NOTE}
          </p>
          {isFarm && canCompareFields ? (
            <Button asChild variant="link" className="self-start px-0 max-md:h-11 max-md:w-full">
              <Link href={withQuery(COMPARISON_PATH, { safra: id })}>Ver o custo por talhão</Link>
            </Button>
          ) : null}
        </div>
      </div>
    );
  }

  return (
    <div className="mx-auto w-full max-w-3xl">
      <DocumentTitle title={title} />
      <PageHeader
        title={title}
        description={
          harvest.data ? (
            <span className="tabular-nums">
              {formatCalendarPeriod(harvest.data.starts_on, harvest.data.ends_on)}
            </span>
          ) : undefined
        }
        breadcrumb={<PageBreadcrumb trail={trail} current="Custos" />}
        primaryAction={usage}
      />
      {content}
    </div>
  );
}

export function HarvestCostsPage({ id }: { id: string }) {
  const canRead = useCan("harvest:read");
  return canRead ? <HarvestCosts id={id} /> : <ForbiddenState />;
}
