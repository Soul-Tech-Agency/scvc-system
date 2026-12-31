import type { ReactNode } from "react";

import { Table, TableBody, TableCaption, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";

import { harvestText } from "@/lib/records/harvests";
import { cn } from "@/lib/utils";

import type { TotalsFigure, TotalsProduct, TotalsSide } from "../api/contracts-totals";
import {
  REMOVED_HARVEST_LABEL,
  TOTALS_TEXTS,
  contractedSituation,
  hasClosedSection,
  hasOpenContracts,
  hasOpenSection,
  hasValueLeft,
  isRemovedName,
  productAnyPartial,
  productLabel,
  situationNote,
  toMoveSituation,
} from "../lib/contracts-totals";
import {
  InfoLine,
  MoneyFigure,
  MoneyLine,
  PartialNote,
  Sacks,
  SacksOnly,
  SituationBadge,
  UnpricedLine,
  ValueLeftLine,
} from "./contracts-totals-parts";

type Row = { key: "sale" | "purchase"; label: string; moveWord: string; side: TotalsSide };

function rowsOf(product: TotalsProduct, farm: boolean): Row[] {
  const rows: Row[] = [];
  if (product.open.sale) {
    rows.push({
      key: "sale",
      label: farm ? TOTALS_TEXTS.farmSale : TOTALS_TEXTS.sale,
      moveWord: TOTALS_TEXTS.toDeliver,
      side: product.open.sale,
    });
  }
  if (product.open.purchase) {
    rows.push({
      key: "purchase",
      label: TOTALS_TEXTS.purchase,
      moveWord: TOTALS_TEXTS.toReceive,
      side: product.open.purchase,
    });
  }
  return rows;
}

function harvestPhrase(harvest: string) {
  return harvest === REMOVED_HARVEST_LABEL ? "em uma safra removida" : `na ${harvestText(harvest)}`;
}

function OpenTable({ product, harvest, rows, farm }: { product: TotalsProduct; harvest: string; rows: Row[]; farm: boolean }) {
  const situation = product.situation;
  return (
    <div className="hidden md:block">
      <Table className="table-fixed">
        <TableCaption className="sr-only">
          {`Totais de ${productLabel(product.product_name)} ${harvestPhrase(harvest)}: venda, compra e situação`}
        </TableCaption>
        <TableHeader>
          <TableRow>
            <TableHead scope="col" className="w-[16%]">
              <span className="sr-only">Tipo</span>
            </TableHead>
            <TableHead scope="col">{TOTALS_TEXTS.contracted}</TableHead>
            <TableHead scope="col">{farm ? TOTALS_TEXTS.farmToMove : TOTALS_TEXTS.toMove}</TableHead>
            <TableHead scope="col" className="w-[36%]">
              {TOTALS_TEXTS.inReais}
            </TableHead>
          </TableRow>
        </TableHeader>
        <TableBody>
          {rows.map((row) => (
            <TableRow key={row.key}>
              <TableHead scope="row" className="whitespace-normal">
                {row.label}
              </TableHead>
              <TableCell className="whitespace-normal align-top">
                <Sacks grams={row.side.contracted.quantity} />
              </TableCell>
              <TableCell className="whitespace-normal align-top">
                <span className="flex flex-col gap-0.5">
                  <Sacks grams={row.side.to_move.quantity} />
                  <span className="text-muted-foreground">{row.moveWord}</span>
                  <ValueLeftLine left={row.side.by_value} />
                </span>
              </TableCell>
              <TableCell className="whitespace-normal align-top">
                <span className="flex flex-col gap-2">
                  <MoneyLine label={TOTALS_TEXTS.contracted} figure={row.side.contracted} />
                  <MoneyLine
                    label={row.key === "sale" ? "A entregar" : "A receber"}
                    figure={row.side.to_move}
                  />
                </span>
              </TableCell>
            </TableRow>
          ))}
          {situation ? (
            <TableRow className="bg-muted/40 font-medium">
              <TableHead scope="row" className="whitespace-normal">
                {TOTALS_TEXTS.situation}
              </TableHead>
              <TableCell className="whitespace-normal align-top">
                <SituationBadge situation={contractedSituation(situation.contracted)} large />
              </TableCell>
              <TableCell className="whitespace-normal align-top">
                <SituationBadge situation={toMoveSituation(situation.to_move)} large />
              </TableCell>
              <TableCell className="whitespace-normal align-top font-normal text-muted-foreground">
                {TOTALS_TEXTS.onlySacks}
              </TableCell>
            </TableRow>
          ) : null}
        </TableBody>
      </Table>
    </div>
  );
}

function Base({ title, children }: { title: string; children: ReactNode }) {
  return (
    <div className="flex flex-col gap-2 border-b py-3 last:border-b-0">
      <h5 className="text-sm font-medium">{title}</h5>
      {children}
    </div>
  );
}

function PhoneItem({ label, children }: { label: string; children: ReactNode }) {
  return (
    <div className="flex flex-col gap-0.5">
      <dt className="text-muted-foreground">{label}</dt>
      <dd className="flex flex-col gap-0.5">{children}</dd>
    </div>
  );
}

function OpenList({ product, rows, farm }: { product: TotalsProduct; rows: Row[]; farm: boolean }) {
  const situation = product.situation;
  return (
    <div className="flex flex-col md:hidden">
      <Base title={TOTALS_TEXTS.contracted}>
        <dl className="flex flex-col gap-2 text-sm">
          {rows.map((row) => (
            <PhoneItem key={row.key} label={row.label}>
              <Sacks grams={row.side.contracted.quantity} />
            </PhoneItem>
          ))}
        </dl>
        {situation ? <SituationBadge situation={contractedSituation(situation.contracted)} large /> : null}
      </Base>
      <Base title={farm ? TOTALS_TEXTS.farmToMove : TOTALS_TEXTS.toMove}>
        <dl className="flex flex-col gap-2 text-sm">
          {rows.map((row) => (
            <PhoneItem key={row.key} label={row.label}>
              <Sacks grams={row.side.to_move.quantity} />
              <ValueLeftLine left={row.side.by_value} />
            </PhoneItem>
          ))}
        </dl>
        {situation ? <SituationBadge situation={toMoveSituation(situation.to_move)} large /> : null}
      </Base>
      <Base title={TOTALS_TEXTS.inReais}>
        <dl className="flex flex-col gap-2 text-sm">
          {rows.map((row) => (
            <PhoneItem key={row.key} label={row.label}>
              <MoneyFigure figure={row.side.contracted} />
              <PartialMark figure={row.side.contracted} />
            </PhoneItem>
          ))}
        </dl>
        <h5 className="text-sm font-medium">{`${TOTALS_TEXTS.toMove} (R$)`}</h5>
        <dl className="flex flex-col gap-2 text-sm">
          {rows.map((row) => (
            <PhoneItem key={row.key} label={row.label}>
              <MoneyFigure figure={row.side.to_move} />
              <PartialMark figure={row.side.to_move} />
            </PhoneItem>
          ))}
        </dl>
        {situation ? <p className="text-sm text-muted-foreground">{TOTALS_TEXTS.onlySacksPhone}</p> : null}
      </Base>
    </div>
  );
}

function PartialMark({ figure }: { figure: TotalsFigure }) {
  if (figure.unpriced_quantity <= 0) return null;
  return (
    <>
      <span className="text-muted-foreground">{TOTALS_TEXTS.partial}</span>
      <UnpricedLine figure={figure} />
    </>
  );
}

function ClosedLines({ product, farm }: { product: TotalsProduct; farm: boolean }) {
  const lines = [
    { key: "sale", label: TOTALS_TEXTS.sale, figure: product.closed.sale },
    ...(farm ? [] : [{ key: "purchase", label: TOTALS_TEXTS.purchase, figure: product.closed.purchase }]),
  ];
  return (
    <div className="flex flex-col gap-1">
      <h5 className="text-sm font-medium text-muted-foreground">{TOTALS_TEXTS.closed}</h5>
      <p className="text-sm text-muted-foreground">{TOTALS_TEXTS.closedHelper}</p>
      <ul className="flex flex-col gap-1 text-sm">
        {lines.flatMap((line) =>
          line.figure ? (
            <li key={line.key} className="flex flex-col gap-0.5">
              <span className="flex flex-wrap items-baseline gap-x-1.5">
                <span>{line.label}</span>
                <SacksOnly grams={line.figure.quantity} />
                <span aria-hidden="true">·</span>
                <MoneyFigure figure={line.figure} />
                {line.figure.unpriced_quantity > 0 ? (
                  <span className="text-muted-foreground">{TOTALS_TEXTS.partial}</span>
                ) : null}
              </span>
              <UnpricedLine figure={line.figure} />
            </li>
          ) : [],
        )}
      </ul>
    </div>
  );
}

export function ProductBlock({
  product,
  harvest,
  farm,
  statusOpen,
}: {
  product: TotalsProduct;
  harvest: string;
  farm: boolean;
  statusOpen: boolean;
}) {
  const rows = rowsOf(product, farm);
  const note = situationNote(product);
  const showOpen = hasOpenSection(product);
  const emptyOpen = statusOpen && showOpen && !hasOpenContracts(product);
  return (
    <section aria-label={`${productLabel(product.product_name)}, ${harvest}`} className="flex flex-col gap-3">
      <h4 className={cn("text-base font-medium", isRemovedName(product.product_name) && "text-muted-foreground")}>
        {productLabel(product.product_name)}
      </h4>
      {showOpen && !emptyOpen ? (
        <>
          <OpenTable product={product} harvest={harvest} rows={rows} farm={farm} />
          <OpenList product={product} rows={rows} farm={farm} />
        </>
      ) : null}
      {emptyOpen ? <p className="text-sm text-muted-foreground">{TOTALS_TEXTS.noOpen}</p> : null}
      {productAnyPartial(product) ? <PartialNote /> : null}
      {product.situation && hasValueLeft(product) ? <InfoLine>{TOTALS_TEXTS.notCounted}</InfoLine> : null}
      {note ? <InfoLine>{note}</InfoLine> : null}
      {hasClosedSection(product) ? <ClosedLines product={product} farm={farm} /> : null}
      {statusOpen && product.has_closed ? (
        <p className="text-sm text-muted-foreground">{TOTALS_TEXTS.closedLine}</p>
      ) : null}
    </section>
  );
}
