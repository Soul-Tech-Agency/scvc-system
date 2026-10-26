"use client";

import { AlertCircle, Calculator, CircleCheck, Info, TriangleAlert } from "lucide-react";
import Link from "next/link";
import { useEffect, useState, type ReactNode } from "react";

import { ErrorAlert } from "@/components/shared/error-state";
import { EmptyState } from "@/components/shared/empty-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { HarvestSelect } from "@/components/shared/harvest-select";
import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { PageHeader } from "@/components/shared/page-header";
import { PeriodFilter } from "@/components/shared/period-filter";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuLabel,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import { Skeleton } from "@/components/ui/skeleton";
import { Table, TableBody, TableCaption, TableCell, TableFooter, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { useCan, useIsOwner } from "@/lib/account/active-company-context";
import { errorMessage, isApiError } from "@/lib/api/api-error";
import { EMPTY_VALUE, formatMoney } from "@/lib/formatters";
import { notify } from "@/lib/notify";
import { PERIOD_PRESET_LABELS, periodDateParams, todayInBrasilia, usePeriodParams } from "@/lib/period";
import { formatHundredths, formatQuantity } from "@/lib/units";
import { useMediaQuery } from "@/lib/use-media-query";
import { cn } from "@/lib/utils";

import { useCostReport, type CostReport } from "../api/cost";
import { COST_ITEMS_PATH, DISCOUNT_ALIASES_PATH, SETTINGS_PATH } from "../lib/paths";

type ReportItem = CostReport["items"][number];
type ReportProduct = CostReport["products"][number];
type HarvestDates = { id: string; starts_on: string; ends_on: string };

export const COST_TEXTS = {
  title: "Custo da secagem e limpeza",
  description: "Quanto custa secar e limpar cada saca, e se a taxa cobrada paga esse custo.",
  change: "Mudar o que entra no custo",
  harvestLabel: "Datas da safra",
  harvestAll: "Escolher",
  explanation: "A taxa é cobrada em toda saca que o produtor retira, seca ou não. Por isso ela é comparada com o custo por saca recebida.",
  noFeeTitle: "Taxa de secagem e limpeza não definida.",
  noFeeText: "Defina a taxa para comparar com o custo por saca.",
  setFee: "Definir a taxa",
  askOwnerFee: "Peça a um dono da companhia para definir a taxa.",
  noGrainTitle: "Nenhum grão recebido no período.",
  noGrainText: "Sem grão não há custo por saca para comparar com a taxa. Escolha outro período.",
  coversNoSurplus: "A taxa cobre o custo, sem sobra.",
  costSection: "O custo no período",
  perReceived: "Por saca recebida",
  perDried: "Por saca que passou no secador",
  noDried: "Nenhum ticket do período tem desconto de umidade. Confira se o código da umidade está marcado em Descontos da balança.",
  markMoisture: "Marcar o desconto de umidade",
  itemsSection: "O que entra no custo",
  itemsCaption: "Categorias que entram no custo da secagem",
  itemsNote: "Entram as parcelas das contas a pagar que vencem no período e os lançamentos de saída digitados à mão com data no período. Uma conta que vence depois do fim do período fica de fora.",
  grainSection: "O grão do período",
  grainCaption: "Grão recebido e grão que passou no secador",
  grainNote: "Contam os tickets de entrada de grão com a segunda pesagem no período, sem pesagem avulsa e sem ticket removido, pelo peso final. Passou no secador: os tickets com desconto de umidade acima de 0 kg.",
  category: "Categoria",
  inPeriod: "No período",
  share: "Percentual",
  counted: "Entra no custo",
  total: "Custo da secagem",
  product: "Produto",
  received: "Recebido",
  dried: "Passou no secador",
  grainTotal: "Total",
  removedCategory: "Categoria removida",
  removedProduct: "Produto removido",
  seeBills: "Ver contas",
  payables: "Contas a pagar da categoria",
  payablesHint: "Aqui entram só as parcelas que vencem no período; a lista mostra a conta inteira.",
  transactions: "Lançamentos da categoria",
  emptyTitle: "Nada entra no custo ainda",
  emptyText: "Escolha as categorias de despesa que são gastos de secar e limpar: lenha, energia, água, o salário de quem trabalha no secador. Cada uma pode entrar inteira ou em parte.",
  emptyAction: "Escolher o que entra no custo",
  emptyAskOwner: "Peça a um dono da companhia para escolher.",
};

function feeLine(report: CostReport): string {
  return `Taxa de secagem e limpeza: ${formatMoney(report.fee_per_sack)} por saca. Custo por saca recebida: ${formatMoney(report.cost_per_received_sack)}.`;
}

function kgText(kg: number): string {
  return formatQuantity(kg, "kg", { base: "kg" });
}

function Sacks({ hundredths, kg, abbr = false }: { hundredths: number; kg: number; abbr?: boolean }) {
  return (
    <>
      {`${formatHundredths(hundredths)} `}
      {abbr ? <abbr title="saca de 60 kg">sc</abbr> : "sc"}
      {` (${kgText(kg)})`}
    </>
  );
}

function productSacks(kg: number): string {
  return `${formatQuantity(kg, "sc", { base: "kg" })} (${kgText(kg)})`;
}

function FeeAlert({ report }: { report: CostReport }) {
  const owner = useIsOwner();
  let variant: "success" | "warning" | "info";
  let title: string;
  let body: ReactNode;
  if (report.received_kg === 0) {
    variant = "info";
    title = COST_TEXTS.noGrainTitle;
    body = <p>{COST_TEXTS.noGrainText}</p>;
  } else if (report.fee_per_sack === null) {
    variant = "info";
    title = COST_TEXTS.noFeeTitle;
    body = (
      <>
        <p>{COST_TEXTS.noFeeText}</p>
        {owner ? (
          <p>
            <Link href={SETTINGS_PATH}>{COST_TEXTS.setFee}</Link>
          </p>
        ) : (
          <p>{COST_TEXTS.askOwnerFee}</p>
        )}
      </>
    );
  } else {
    const difference = report.difference_per_sack ?? 0;
    variant = difference < 0 ? "warning" : "success";
    title =
      difference > 0
        ? `A taxa cobre o custo: sobram ${formatMoney(difference)} por saca.`
        : difference === 0
          ? COST_TEXTS.coversNoSurplus
          : `A taxa não cobre o custo: faltam ${formatMoney(-difference)} por saca.`;
    body = <p>{feeLine(report)}</p>;
  }
  const Icon = variant === "success" ? CircleCheck : variant === "warning" ? TriangleAlert : Info;
  return (
    <Alert variant={variant} role="status">
      <Icon aria-hidden="true" />
      <AlertTitle>
        <h2 className="font-medium">{title}</h2>
      </AlertTitle>
      <AlertDescription>
        {body}
        <p>{COST_TEXTS.explanation}</p>
      </AlertDescription>
    </Alert>
  );
}

function BillsMenu({ item, from, to }: { item: ReportItem; from: string; to: string }) {
  const canTitles = useCan("title:read");
  const canTransactions = useCan("transaction:read");
  if (item.category_name === null || (!canTitles && !canTransactions)) return null;
  const range = `periodo=personalizado&de=${from}&ate=${to}`;
  return (
    <DropdownMenu>
      <DropdownMenuTrigger asChild>
        <Button type="button" variant="outline" size="sm" aria-label={`Ver contas de ${item.category_name}`} className="max-md:h-11 max-md:w-full">
          {COST_TEXTS.seeBills}
        </Button>
      </DropdownMenuTrigger>
      <DropdownMenuContent align="end" className="w-auto max-w-80">
        {canTitles ? (
          <>
            <DropdownMenuItem asChild className="max-md:min-h-11">
              <Link href={`/financeiro/contas-a-pagar?categoria=${item.category_id}&situacao=todas&${range}`}>{COST_TEXTS.payables}</Link>
            </DropdownMenuItem>
            <DropdownMenuLabel className="text-xs font-normal text-muted-foreground">{COST_TEXTS.payablesHint}</DropdownMenuLabel>
          </>
        ) : null}
        {canTransactions ? (
          <DropdownMenuItem asChild className="max-md:min-h-11">
            <Link href={`/financeiro/lancamentos?categoria=${item.category_id}&${range}`}>{COST_TEXTS.transactions}</Link>
          </DropdownMenuItem>
        ) : null}
      </DropdownMenuContent>
    </DropdownMenu>
  );
}

function CategoryName({ item }: { item: ReportItem }) {
  return item.category_name === null ? (
    <span className="text-muted-foreground">{COST_TEXTS.removedCategory}</span>
  ) : (
    <>{item.category_name}</>
  );
}

function ProductName({ product }: { product: ReportProduct }) {
  return product.product_name ? <>{product.product_name}</> : <span className="text-muted-foreground">{COST_TEXTS.removedProduct}</span>;
}

function ItemsSection({ report, isDesktop }: { report: CostReport; isDesktop: boolean }) {
  return (
    <section aria-labelledby="cost-items" className="flex flex-col gap-3">
      <h2 id="cost-items" className="text-lg font-semibold">
        {COST_TEXTS.itemsSection}
      </h2>
      {isDesktop ? (
        <div className="rounded-lg border">
          <Table>
            <TableCaption className="sr-only">{COST_TEXTS.itemsCaption}</TableCaption>
            <TableHeader>
              <TableRow>
                <TableHead>{COST_TEXTS.category}</TableHead>
                <TableHead className="text-right">{COST_TEXTS.inPeriod}</TableHead>
                <TableHead className="text-right">{COST_TEXTS.share}</TableHead>
                <TableHead className="text-right">{COST_TEXTS.counted}</TableHead>
                <TableHead className="text-right">
                  <span className="sr-only">{COST_TEXTS.seeBills}</span>
                </TableHead>
              </TableRow>
            </TableHeader>
            <TableBody>
              {report.items.map((item) => (
                <TableRow key={item.category_id}>
                  <TableCell className="whitespace-normal">
                    <CategoryName item={item} />
                  </TableCell>
                  <TableCell className="text-right tabular-nums">{formatMoney(item.total)}</TableCell>
                  <TableCell className="text-right tabular-nums">{`${item.share}%`}</TableCell>
                  <TableCell className="text-right tabular-nums">{formatMoney(item.counted)}</TableCell>
                  <TableCell className="text-right">
                    <BillsMenu item={item} from={report.from} to={report.to} />
                  </TableCell>
                </TableRow>
              ))}
            </TableBody>
            <TableFooter>
              <TableRow>
                <TableHead scope="row" colSpan={3}>
                  {COST_TEXTS.total}
                </TableHead>
                <TableCell className="text-right font-medium tabular-nums">{formatMoney(report.cost)}</TableCell>
                <TableCell />
              </TableRow>
            </TableFooter>
          </Table>
        </div>
      ) : (
        <ul aria-label={COST_TEXTS.itemsCaption} className="flex flex-col divide-y rounded-lg border">
          {report.items.map((item) => (
            <li key={item.category_id} className="flex flex-col gap-2 p-3">
              <h3 className="font-medium">
                <CategoryName item={item} />
              </h3>
              <LabeledValueList>
                <LabeledValue label={COST_TEXTS.inPeriod} value={formatMoney(item.total)} />
                <LabeledValue label={COST_TEXTS.share} value={`${item.share}%`} />
                <LabeledValue label={COST_TEXTS.counted} value={formatMoney(item.counted)} />
              </LabeledValueList>
              <BillsMenu item={item} from={report.from} to={report.to} />
            </li>
          ))}
          <li className="p-3">
            <LabeledValueList>
              <LabeledValue label={COST_TEXTS.total} value={formatMoney(report.cost)} className="font-medium" />
            </LabeledValueList>
          </li>
        </ul>
      )}
      <p className="text-sm text-muted-foreground">{COST_TEXTS.itemsNote}</p>
    </section>
  );
}

function GrainSection({ report, isDesktop }: { report: CostReport; isDesktop: boolean }) {
  const canMark = useCan("discount_alias:read");
  const receivedTotal = <Sacks hundredths={report.received_sacks} kg={report.received_kg} />;
  const driedTotal = <Sacks hundredths={report.dried_sacks} kg={report.dried_kg} />;
  return (
    <section aria-labelledby="cost-grain" className="flex flex-col gap-3">
      <h2 id="cost-grain" className="text-lg font-semibold">
        {COST_TEXTS.grainSection}
      </h2>
      {isDesktop ? (
        <div className="rounded-lg border">
          <Table>
            <TableCaption className="sr-only">{COST_TEXTS.grainCaption}</TableCaption>
            <TableHeader>
              <TableRow>
                <TableHead>{COST_TEXTS.product}</TableHead>
                <TableHead className="text-right">{COST_TEXTS.received}</TableHead>
                <TableHead className="text-right">{COST_TEXTS.dried}</TableHead>
              </TableRow>
            </TableHeader>
            <TableBody>
              {report.products.map((product) => (
                <TableRow key={product.product_id}>
                  <TableCell className="whitespace-normal">
                    <ProductName product={product} />
                  </TableCell>
                  <TableCell className="text-right tabular-nums">{productSacks(product.received_kg)}</TableCell>
                  <TableCell className="text-right tabular-nums">{productSacks(product.dried_kg)}</TableCell>
                </TableRow>
              ))}
            </TableBody>
            <TableFooter>
              <TableRow>
                <TableHead scope="row">{COST_TEXTS.grainTotal}</TableHead>
                <TableCell className="text-right font-medium tabular-nums">{receivedTotal}</TableCell>
                <TableCell className="text-right font-medium tabular-nums">{driedTotal}</TableCell>
              </TableRow>
            </TableFooter>
          </Table>
        </div>
      ) : (
        <ul aria-label={COST_TEXTS.grainCaption} className="flex flex-col divide-y rounded-lg border">
          {report.products.map((product) => (
            <li key={product.product_id} className="flex flex-col gap-2 p-3">
              <h3 className="font-medium">
                <ProductName product={product} />
              </h3>
              <LabeledValueList>
                <LabeledValue label={COST_TEXTS.received} value={productSacks(product.received_kg)} />
                <LabeledValue label={COST_TEXTS.dried} value={productSacks(product.dried_kg)} />
              </LabeledValueList>
            </li>
          ))}
          <li className="flex flex-col gap-2 p-3">
            <h3 className="font-medium">{COST_TEXTS.grainTotal}</h3>
            <LabeledValueList>
              <LabeledValue label={COST_TEXTS.received} value={receivedTotal} />
              <LabeledValue label={COST_TEXTS.dried} value={driedTotal} />
            </LabeledValueList>
          </li>
        </ul>
      )}
      <p className="text-sm text-muted-foreground">
        {COST_TEXTS.grainNote}
        {canMark ? (
          <>
            {" "}
            <Link href={DISCOUNT_ALIASES_PATH} className="underline underline-offset-3">
              {COST_TEXTS.markMoisture}
            </Link>
          </>
        ) : null}
      </p>
    </section>
  );
}

function PerSack({ cents, hundredths, kg, abbr }: { cents: number | null; hundredths: number; kg: number; abbr?: boolean }) {
  if (cents === null) return <span>{EMPTY_VALUE}</span>;
  return (
    <span className="flex flex-wrap items-baseline gap-x-3">
      <span className="tabular-nums">{formatMoney(cents)}</span>
      <span className="text-sm text-muted-foreground tabular-nums">
        <Sacks hundredths={hundredths} kg={kg} abbr={abbr} />
      </span>
    </span>
  );
}

function Figures({ report }: { report: CostReport }) {
  const canMark = useCan("discount_alias:read");
  const noGrain = report.received_kg === 0;
  return (
    <section aria-labelledby="cost-figures" className="flex flex-col gap-3">
      <h2 id="cost-figures" className="text-lg font-semibold">
        {COST_TEXTS.costSection}
      </h2>
      <p className="text-2xl font-semibold tabular-nums">{formatMoney(report.cost)}</p>
      <LabeledValueList>
        <LabeledValue
          label={COST_TEXTS.perReceived}
          value={
            noGrain ? (
              <span>
                {EMPTY_VALUE} <span className="text-sm text-muted-foreground">{COST_TEXTS.noGrainTitle}</span>
              </span>
            ) : (
              <PerSack cents={report.cost_per_received_sack} hundredths={report.received_sacks} kg={report.received_kg} abbr />
            )
          }
        />
        <LabeledValue
          label={COST_TEXTS.perDried}
          value={<PerSack cents={report.cost_per_dried_sack} hundredths={report.dried_sacks} kg={report.dried_kg} abbr={noGrain} />}
        />
      </LabeledValueList>
      {!noGrain && report.dried_kg === 0 ? (
        <Alert variant="info" role="status">
          <AlertCircle aria-hidden="true" />
          <AlertDescription>
            <p>{COST_TEXTS.noDried}</p>
            {canMark ? (
              <p>
                <Link href={DISCOUNT_ALIASES_PATH}>{COST_TEXTS.markMoisture}</Link>
              </p>
            ) : null}
          </AlertDescription>
        </Alert>
      ) : null}
    </section>
  );
}

function ReportSkeleton() {
  return (
    <div role="status" aria-busy="true" className="flex flex-col gap-6">
      <span className="sr-only">Carregando…</span>
      <Skeleton className="h-24" />
      <Skeleton className="h-8 w-48" />
      <Skeleton className="h-16" />
      <div className="flex flex-col gap-2">
        {Array.from({ length: 4 }, (_, row) => (
          <Skeleton key={row} className="h-10" />
        ))}
      </div>
    </div>
  );
}

function NothingCounts() {
  const canUpdate = useCan("drying_cost:update");
  return (
    <EmptyState
      icon={Calculator}
      title={COST_TEXTS.emptyTitle}
      headingLevel={2}
      description={
        <>
          {COST_TEXTS.emptyText}
          {canUpdate ? null : <span className="mt-2 block">{COST_TEXTS.emptyAskOwner}</span>}
        </>
      }
      action={
        canUpdate ? (
          <Button asChild>
            <Link href={COST_ITEMS_PATH}>{COST_TEXTS.emptyAction}</Link>
          </Button>
        ) : null
      }
    />
  );
}

function CostReportView() {
  const canUpdate = useCan("drying_cost:update");
  const isDesktop = useMediaQuery("(min-width: 768px)", true);
  const period = usePeriodParams({ defaultPreset: "mes-passado" });
  const [harvest, setHarvest] = useState<HarvestDates | null>(null);
  const range = periodDateParams(period.value, todayInBrasilia());
  const from = range.from ?? "";
  const to = range.to ?? "";
  const report = useCostReport({ from, to }, { enabled: from !== "" && to !== "" });

  const { isRefetchError, error: reportError, errorUpdatedAt } = report;
  useEffect(() => {
    if (isRefetchError && !(isApiError(reportError) && reportError.status === 403)) notify.error(errorMessage(reportError));
  }, [isRefetchError, reportError, errorUpdatedAt]);

  if (isApiError(report.error) && report.error.status === 403) return <ForbiddenState />;

  const harvestValue =
    harvest && period.value.preset === "personalizado" && period.value.from === harvest.starts_on && period.value.to === harvest.ends_on
      ? harvest.id
      : null;
  const data = report.data;
  const fetching = report.isFetching && data !== undefined;

  let body: ReactNode;
  if (!data && report.error) {
    body = <ErrorAlert message={errorMessage(report.error)} onRetry={() => void report.refetch()} />;
  } else if (!data) {
    body = <ReportSkeleton />;
  } else if (data.items.length === 0) {
    body = <NothingCounts />;
  } else {
    body = (
      <div aria-busy={fetching || undefined} className={cn("flex flex-col gap-8", fetching && "opacity-60")}>
        <FeeAlert report={data} />
        <Figures report={data} />
        <ItemsSection report={data} isDesktop={isDesktop} />
        <GrainSection report={data} isDesktop={isDesktop} />
      </div>
    );
  }

  return (
    <div className="flex max-w-4xl flex-col">
      <PageHeader
        title={COST_TEXTS.title}
        description={COST_TEXTS.description}
        primaryAction={
          canUpdate ? (
            <Button asChild variant="outline" className="max-sm:h-11 max-sm:w-full">
              <Link href={COST_ITEMS_PATH}>{COST_TEXTS.change}</Link>
            </Button>
          ) : null
        }
      />
      <div className="mb-6 flex flex-col gap-2 md:flex-row md:flex-wrap md:items-center">
        <PeriodFilter value={period.value} onChange={period.setValue} className="max-md:w-full" />
        <HarvestSelect
          variant="filter"
          label={COST_TEXTS.harvestLabel}
          allLabel={COST_TEXTS.harvestAll}
          value={harvestValue}
          onChange={(_id, chosen) => {
            if (!chosen) return;
            setHarvest({ id: chosen.id, starts_on: chosen.starts_on, ends_on: chosen.ends_on });
            period.setValue({ preset: "personalizado", from: chosen.starts_on, to: chosen.ends_on });
          }}
        />
      </div>
      <p className="sr-only" aria-live="polite">
        {data ? `Atualizado para ${PERIOD_PRESET_LABELS[period.value.preset]}` : ""}
      </p>
      {body}
    </div>
  );
}

export function CostPage() {
  const canRead = useCan("drying_cost:read");
  return canRead ? <CostReportView /> : <ForbiddenState />;
}
