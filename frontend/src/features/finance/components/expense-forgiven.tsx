import { CircleSlash } from "lucide-react";
import { useId, type ReactNode } from "react";

import { Money } from "@/components/shared/formatted-values";
import { Table, TableBody, TableCell, TableFooter, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { cn } from "@/lib/utils";

import type { ExpenseForgiven, ForgivenAmounts } from "../api/expense-report";
import { Comparison, PERSONNEL_HELPER, REMOVED_MARK } from "./expense-category-table";
import { ChangeLine, ComparedUntil, PERSONNEL_NAME, type ComparisonNames } from "./expense-summary";

export const FORGIVEN_TEXTS = {
  heading: "Perdoado pelo credor",
  help: "Contas a pagar que o credor perdoou. Não entram em Pago nem no total.",
  inPeriod: "no período",
  byCategory: "Por categoria, na tabela abaixo.",
  noneWord: "perdão",
  tableHeading: "Perdoado pelo credor, por categoria",
  caption: (periodName: string) => `Perdoado pelo credor por categoria em ${periodName}`,
  category: "Categoria",
  forgiven: "Perdoado no período",
  forgivenShort: "Perdoado",
  total: "Total perdoado",
  totalWithoutPersonnel: "Total perdoado, sem pessoal",
  outsideHeading: "Fora do total",
  outsideSuffix: ", fora do total",
  grain: "Compras de grão",
  withheld: "Impostos retidos repassados",
  outsideSentence: "Compras de grão e impostos retidos perdoados não entram no total acima, como nos gastos.",
} as const;

type ForgivenRow = ForgivenAmounts & { key: string; name: ReactNode; helper?: string; hiddenSuffix?: string };

function rowsOf(forgiven: ExpenseForgiven): ForgivenRow[] {
  const rows: ForgivenRow[] = forgiven.categories.map((line) => ({
    ...line,
    key: line.category_id,
    name: (
      <>
        {line.category_name}
        {line.removed ? <span className="text-muted-foreground">{` ${REMOVED_MARK}`}</span> : null}
      </>
    ),
  }));
  if (forgiven.personnel) {
    rows.push({ ...forgiven.personnel, key: "personnel", name: PERSONNEL_NAME, helper: PERSONNEL_HELPER });
  }
  return rows;
}

export function outsideRowsOf(forgiven: ExpenseForgiven): ForgivenRow[] {
  const { grain_purchase: grain, withheld_taxes: withheld } = forgiven.outside;
  return [
    ...(grain ? [{ ...grain, key: "grain", name: FORGIVEN_TEXTS.grain, hiddenSuffix: FORGIVEN_TEXTS.outsideSuffix }] : []),
    ...(withheld
      ? [{ ...withheld, key: "withheld", name: FORGIVEN_TEXTS.withheld, hiddenSuffix: FORGIVEN_TEXTS.outsideSuffix }]
      : []),
  ];
}

export function ForgivenSummary({ forgiven, names }: { forgiven: ExpenseForgiven; names: ComparisonNames }) {
  const headingId = useId();
  const { total } = forgiven;
  return (
    <section aria-labelledby={headingId} className="flex flex-col gap-1">
      <h3 id={headingId} className="flex items-center gap-2 font-semibold">
        <CircleSlash aria-hidden="true" className="size-4 shrink-0" />
        {FORGIVEN_TEXTS.heading}
      </h3>
      <p className="max-w-prose text-sm text-muted-foreground">{FORGIVEN_TEXTS.help}</p>
      <p className="flex flex-wrap items-baseline gap-x-1 tabular-nums">
        <Money value={total.forgiven} />
        <span>{FORGIVEN_TEXTS.inPeriod}</span>
      </p>
      <ChangeLine
        current={total.forgiven}
        base={total.previous_forgiven}
        name={names.previous}
        noneWord={FORGIVEN_TEXTS.noneWord}
      />
      {names.yearBefore ? (
        <ChangeLine
          current={total.forgiven}
          base={total.year_before_forgiven}
          name={names.yearBefore}
          noneWord={FORGIVEN_TEXTS.noneWord}
        />
      ) : null}
      <p className="text-sm text-muted-foreground">{FORGIVEN_TEXTS.byCategory}</p>
    </section>
  );
}

function AmountsRow({
  row,
  yearBefore,
  isTotal = false,
}: {
  row: ForgivenRow;
  yearBefore: boolean;
  isTotal?: boolean;
}) {
  const cell = cn("px-3 align-top text-right tabular-nums", isTotal && "font-semibold");
  return (
    <TableRow className={cn(isTotal && "hover:bg-transparent")}>
      <TableHead
        scope="row"
        className={cn("h-auto px-3 py-2 align-top whitespace-normal", isTotal ? "font-semibold" : "font-normal")}
      >
        <span className="wrap-anywhere">{row.name}</span>
        {row.hiddenSuffix ? <span className="sr-only">{row.hiddenSuffix}</span> : null}
        {row.helper ? <span className="block text-sm text-muted-foreground">{row.helper}</span> : null}
      </TableHead>
      <TableCell className={cell}>
        <Money value={row.forgiven} />
      </TableCell>
      <TableCell className={cell}>
        <span className="flex flex-col items-end gap-2">
          <Comparison current={row.forgiven} base={row.previous_forgiven} />
          {yearBefore ? (
            <span className="lg:hidden">
              <Comparison current={row.forgiven} base={row.year_before_forgiven} />
            </span>
          ) : null}
        </span>
      </TableCell>
      {yearBefore ? (
        <TableCell className={cn(cell, "hidden lg:table-cell")}>
          <Comparison current={row.forgiven} base={row.year_before_forgiven} />
        </TableCell>
      ) : null}
    </TableRow>
  );
}

function ForgivenHeader({ names }: { names: ComparisonNames }) {
  const yearBefore = names.yearBeforeHeader;
  return (
    <TableHeader>
      <TableRow className="hover:bg-transparent">
        <TableHead scope="col" className="rounded-tl-lg bg-muted px-3">
          {FORGIVEN_TEXTS.category}
        </TableHead>
        <TableHead scope="col" className="bg-muted px-3 text-right whitespace-normal">
          {FORGIVEN_TEXTS.forgiven}
        </TableHead>
        <TableHead scope="col" className={cn("bg-muted px-3 text-right whitespace-normal", !yearBefore && "rounded-tr-lg")}>
          {names.previousHeader}
          {yearBefore ? <span className="block lg:hidden">{yearBefore}</span> : null}
        </TableHead>
        {yearBefore ? (
          <TableHead scope="col" className="hidden rounded-tr-lg bg-muted px-3 text-right whitespace-normal lg:table-cell">
            {yearBefore}
          </TableHead>
        ) : null}
      </TableRow>
    </TableHeader>
  );
}

function PhoneRow({ row, names, className }: { row: ForgivenRow; names: ComparisonNames; className?: string }) {
  const pairs = [
    { label: FORGIVEN_TEXTS.forgivenShort, value: <Money value={row.forgiven} /> },
    { label: names.previousHeader, value: <Comparison current={row.forgiven} base={row.previous_forgiven} /> },
    ...(names.yearBeforeHeader
      ? [{ label: names.yearBeforeHeader, value: <Comparison current={row.forgiven} base={row.year_before_forgiven} /> }]
      : []),
  ];
  return (
    <li className={cn("flex flex-col gap-2 p-3", className)}>
      <div>
        <span className="wrap-anywhere">{row.name}</span>
        {row.helper ? <span className="block text-sm text-muted-foreground">{row.helper}</span> : null}
      </div>
      <dl className="grid grid-cols-[auto_1fr] gap-x-4 gap-y-1 text-sm">
        {pairs.map((pair) => (
          <div key={pair.label} className="contents">
            <dt>{pair.label}</dt>
            <dd className="text-right">{pair.value}</dd>
          </div>
        ))}
      </dl>
    </li>
  );
}

export function ForgivenTable({
  forgiven,
  names,
  periodName,
  comparedUntil,
  isPhone,
}: {
  forgiven: ExpenseForgiven;
  names: ComparisonNames;
  periodName: string;
  comparedUntil: string | null;
  isPhone: boolean;
}) {
  const headingId = useId();
  const helpId = useId();
  const outsideId = useId();
  const rows = rowsOf(forgiven);
  const outside = outsideRowsOf(forgiven);
  const yearBefore = names.yearBeforeHeader !== null;
  const totalRow: ForgivenRow = {
    ...forgiven.total,
    key: "total",
    name: forgiven.personnel ? FORGIVEN_TEXTS.total : FORGIVEN_TEXTS.totalWithoutPersonnel,
  };
  const caption = FORGIVEN_TEXTS.caption(periodName);

  return (
    <section aria-labelledby={headingId} className="flex flex-col gap-3">
      <h2 id={headingId} className="flex items-center gap-2 text-lg font-semibold">
        <CircleSlash aria-hidden="true" className="size-4 shrink-0" />
        {FORGIVEN_TEXTS.tableHeading}
      </h2>
      <p id={helpId} className="max-w-prose text-sm text-muted-foreground">
        {FORGIVEN_TEXTS.help}
      </p>
      {comparedUntil ? <ComparedUntil date={comparedUntil} /> : null}
      {isPhone ? (
        <ul aria-label={caption} aria-describedby={helpId} className="divide-y rounded-lg border">
          {rows.map((row) => (
            <PhoneRow key={row.key} row={row} names={names} />
          ))}
          <PhoneRow row={totalRow} names={names} className="bg-muted/50 font-medium" />
        </ul>
      ) : (
        <div className="rounded-lg border">
          <Table aria-describedby={helpId}>
            <caption className="sr-only">{caption}</caption>
            <ForgivenHeader names={names} />
            <TableBody>
              {rows.map((row) => (
                <AmountsRow key={row.key} row={row} yearBefore={yearBefore} />
              ))}
            </TableBody>
            <TableFooter>
              <AmountsRow row={totalRow} yearBefore={yearBefore} isTotal />
            </TableFooter>
            {outside.length > 0 ? (
              <TableBody aria-labelledby={outsideId}>
                <TableRow className="hover:bg-transparent">
                  <TableHead scope="rowgroup" colSpan={yearBefore ? 4 : 3} className="h-auto px-3 pt-4 pb-1">
                    <h3 id={outsideId} className="font-semibold text-muted-foreground">
                      {FORGIVEN_TEXTS.outsideHeading}
                    </h3>
                  </TableHead>
                </TableRow>
                {outside.map((row) => (
                  <AmountsRow key={row.key} row={row} yearBefore={yearBefore} />
                ))}
              </TableBody>
            ) : null}
          </Table>
        </div>
      )}
      {outside.length > 0 && isPhone ? (
        <section aria-labelledby={outsideId} className="flex flex-col gap-2">
          <h3 id={outsideId} className="font-semibold text-muted-foreground">
            {FORGIVEN_TEXTS.outsideHeading}
          </h3>
          <ul aria-labelledby={outsideId} className="divide-y rounded-lg border">
            {outside.map((row) => (
              <PhoneRow key={row.key} row={row} names={names} />
            ))}
          </ul>
        </section>
      ) : null}
      {outside.length > 0 ? (
        <p className="max-w-prose text-sm text-muted-foreground">{FORGIVEN_TEXTS.outsideSentence}</p>
      ) : null}
    </section>
  );
}
