"use client";

import { useId, useState } from "react";

import { ErrorAlert } from "@/components/shared/error-state";
import { Quantity } from "@/components/shared/formatted-values";
import { LoadingState } from "@/components/shared/loading-state";
import { PeriodFilter } from "@/components/shared/period-filter";
import { TextLink } from "@/components/shared/text-link";
import { Table, TableBody, TableCaption, TableCell, TableHead, TableRow } from "@/components/ui/table";
import { useCan, useIsOwner } from "@/lib/account/active-company-context";
import { errorMessage, isApiError } from "@/lib/api/api-error";
import { formatCalendarPeriod } from "@/lib/formatters";
import { periodDateParams, todayInBrasilia, usePeriodParams } from "@/lib/period";
import { cn } from "@/lib/utils";

import { useResidueReport, type ResidueReportData, type ResidueReportProduct } from "../api/residue-report";
import type { ResidueSetting } from "../api/residue-settings";
import { GRAIN_DEBTS_PATH, GRAIN_DEBTS_TITLE } from "../lib/grain-debts";
import { isForbidden } from "../lib/page-errors";

const TEXTS = {
  heading: "Movimento do resíduo",
  ownStock: "Só o estoque da companhia.",
  forbidden: "Você não tem permissão para ver o relatório.",
  nothingYet: "Nenhum movimento de resíduo neste período. Escolha outro período. O resíduo da limpeza aparece aqui quando for lançado no estoque.",
  chooseProduct: "Escolha acima o produto que recebe o resíduo.",
  neverProduced: "Nenhum resíduo da limpeza foi lançado ainda.",
  nothingMoved: "Nenhum movimento de resíduo neste período. Escolha outro período.",
  productStill: "Sem movimento neste período.",
  opening: "Saldo no início",
  closing: "Saldo no fim",
  closingHint: "Não desconta o resíduo que um parceiro levou e ainda deve.",
};

type Movement = {
  figure: "produced" | "bought" | "sold" | "donated" | "without_buyer" | "used" | "corrections" | "other";
  label: string;
  leaves?: boolean;
  hint?: string;
};

const MOVEMENTS: Movement[] = [
  { figure: "produced", label: "Produzido na limpeza" },
  { figure: "bought", label: "Comprado ou lançado à mão" },
  {
    figure: "sold",
    label: "Vendido",
    leaves: true,
    hint: "A carga vendida não gera conta a receber: lance o valor em Contas a receber.",
  },
  { figure: "donated", label: "Doado", leaves: true },
  {
    figure: "without_buyer",
    label: "Saiu pela balança sem comprador",
    leaves: true,
    hint: "O ticket saiu sem cliente vinculado. Pode ser uma venda.",
  },
  { figure: "used", label: "Usado ou perdido", leaves: true },
  { figure: "corrections", label: "Correções" },
  { figure: "other", label: "Outros movimentos", hint: "Por exemplo, a transferência para outra companhia." },
];

const NAMES = new Intl.ListFormat("pt-BR", { type: "conjunction" });

function hasMoved(product: ResidueReportProduct): boolean {
  return MOVEMENTS.some(({ figure }) => product[figure] !== 0);
}

function Line({
  label,
  hint,
  value,
  signed,
  strong,
}: {
  label: string;
  hint?: string;
  value: number;
  signed?: boolean;
  strong?: boolean;
}) {
  return (
    <TableRow>
      <TableHead
        scope="row"
        className={cn("h-auto px-3 py-2 align-top whitespace-normal", strong ? "font-semibold" : "font-normal")}
      >
        {label}
        {hint ? <span className="block font-normal text-muted-foreground">{hint}</span> : null}
      </TableHead>
      <TableCell className={cn("px-3 text-right align-top", strong && "font-semibold")}>
        <Quantity
          value={value}
          unit="sc"
          also="kg"
          signed={signed}
          className="sm:flex-row sm:justify-end sm:gap-4 sm:[&>span:last-child]:min-w-28"
        />
      </TableCell>
    </TableRow>
  );
}

function ProductFigures({
  product,
  period,
  grains,
  still,
}: {
  product: ResidueReportProduct;
  period: string;
  grains: string[];
  still: boolean;
}) {
  return (
    <div className="flex flex-col gap-2">
      <div className="flex flex-col gap-1 text-sm">
        <h3 className="text-base font-medium wrap-anywhere">
          {product.removed ? `${product.product_name} (removido)` : product.product_name}
        </h3>
        {grains.length > 0 ? (
          <p className="text-muted-foreground">{`Recebe o resíduo de: ${NAMES.format(grains)}`}</p>
        ) : null}
        {still ? <p>{TEXTS.productStill}</p> : null}
      </div>
      <div className="surface">
        <Table>
          <TableCaption className="sr-only">{`Movimento de ${product.product_name} de ${period}`}</TableCaption>
          <TableBody>
            <Line label={TEXTS.opening} value={product.opening} />
            {MOVEMENTS.map(({ figure, label, leaves, hint }) => (
              <Line
                key={figure}
                label={label}
                hint={product[figure] === 0 ? undefined : hint}
                value={leaves ? 0 - product[figure] : product[figure]}
                signed
              />
            ))}
            <Line label={TEXTS.closing} hint={TEXTS.closingHint} value={product.closing} strong />
          </TableBody>
        </Table>
      </div>
    </div>
  );
}

function Figures({
  report,
  period,
  settings,
}: {
  report: ResidueReportData;
  period: string;
  settings: ResidueSetting[] | undefined;
}) {
  const isOwner = useIsOwner();
  const { ever_produced: everProduced, products } = report;
  const moved = products.some(hasMoved);

  if (!moved && products.every((product) => product.opening === 0)) {
    if (everProduced) return <p>{TEXTS.nothingMoved}</p>;
    const noneChosen = isOwner && settings?.every((row) => row.residue_product_id === null);
    return <p>{noneChosen ? `${TEXTS.nothingYet} ${TEXTS.chooseProduct}` : TEXTS.nothingYet}</p>;
  }
  return (
    <>
      {moved ? null : <p>{TEXTS.nothingMoved}</p>}
      {moved && !everProduced ? <p>{TEXTS.neverProduced}</p> : null}
      {products.map((product) => (
        <ProductFigures
          key={product.product_id}
          product={product}
          period={period}
          grains={(settings ?? [])
            .filter((row) => row.residue_product_id === product.product_id)
            .map((row) => row.grain_product_name)}
          still={moved && !hasMoved(product)}
        />
      ))}
    </>
  );
}

function Report({ settings }: { settings: ResidueSetting[] | undefined }) {
  const headingId = useId();
  const [today] = useState(() => todayInBrasilia());
  const [changed, setChanged] = useState(false);
  const period = usePeriodParams({ defaultPreset: "mes" });
  const { from = today, to = today } = periodDateParams(period.value, today);
  const report = useResidueReport({ from, to });
  const { data, error, isPlaceholderData } = report;
  const dates = formatCalendarPeriod(from, to);
  const refusedPeriod = isApiError(error) && error.status === 422 ? error.message : undefined;

  return (
    <section aria-labelledby={headingId} className="mt-10 flex flex-col gap-4">
      <div className="flex flex-col gap-1">
        <h2 id={headingId} className="text-lg font-semibold tracking-tight">
          {TEXTS.heading}
        </h2>
        <p className="text-sm text-muted-foreground">
          {TEXTS.ownStock}{" "}
          <TextLink href={GRAIN_DEBTS_PATH} className="max-md:inline-flex max-md:min-h-11 max-md:items-center">
            {`Ver ${GRAIN_DEBTS_TITLE}`}
          </TextLink>
        </p>
      </div>
      {isForbidden(error) ? (
        <p>{TEXTS.forbidden}</p>
      ) : (
        <>
          <div>
            <PeriodFilter
              value={period.value}
              onChange={(next) => {
                setChanged(true);
                period.setValue(next);
              }}
              error={refusedPeriod}
            />
          </div>
          <p role="status" className="sr-only">
            {changed && data && !isPlaceholderData ? `Relatório de ${dates} atualizado` : null}
          </p>
          {report.isPending ? <LoadingState rows={6} mobileRows={6} /> : null}
          {error && !refusedPeriod ? (
            <ErrorAlert message={errorMessage(error)} onRetry={() => void report.refetch()} />
          ) : null}
          {data ? (
            <div
              aria-busy={isPlaceholderData || undefined}
              className={cn("flex flex-col gap-6", isPlaceholderData && "opacity-60")}
            >
              <Figures report={data} period={dates} settings={settings} />
            </div>
          ) : null}
        </>
      )}
    </section>
  );
}

export function ResidueReport({ settings }: { settings: ResidueSetting[] | undefined }) {
  const canReadMovements = useCan("movement:read");
  const canReadBalances = useCan("stock_balance:read");
  return canReadMovements && canReadBalances ? <Report settings={settings} /> : null;
}
