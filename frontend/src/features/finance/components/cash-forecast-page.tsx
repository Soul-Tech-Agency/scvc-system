"use client";

import { CalendarCheck, Info, TriangleAlert } from "lucide-react";
import { parseAsBoolean, parseAsStringLiteral, useQueryStates } from "nuqs";
import { useId, type ReactNode } from "react";

import { DataTable, createDataTableColumnHelper } from "@/components/shared/data-table";
import { EmptyState } from "@/components/shared/empty-state";
import { ErrorAlert } from "@/components/shared/error-state";
import { FilterSelect } from "@/components/shared/filter-select";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { Money } from "@/components/shared/formatted-values";
import { CreateLink } from "@/components/shared/list-parts";
import { LoadingState } from "@/components/shared/loading-state";
import { PageHeader } from "@/components/shared/page-header";
import { TextLink } from "@/components/shared/text-link";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Label } from "@/components/ui/label";
import { Switch } from "@/components/ui/switch";
import { useCan } from "@/lib/account/active-company-context";
import { errorMessage } from "@/lib/api/api-error";
import { formatCalendarDate } from "@/lib/formatters";
import { addDays, todayInBrasilia } from "@/lib/period";
import { cn } from "@/lib/utils";

import { useCashForecast, type CashForecast, type CashForecastLine } from "../api/cash-forecast";
import {
  CASH_FORECAST_TEXTS as TEXTS,
  FORECAST_DAYS,
  FORECAST_DAY_OPTIONS,
  FORECAST_GROUPS,
  FORECAST_GROUP_OPTIONS,
  advancesText,
  lineLabel,
  notCounted,
  overdueInBalance,
  pendingItems,
  type CountedOverdue,
} from "../lib/cash-forecast";
import { isForbidden } from "../lib/page-errors";
import { FINANCE_PATHS, newTitlePath } from "../lib/paths";

const forecastParams = {
  prazo: parseAsStringLiteral(FORECAST_DAYS),
  agrupar: parseAsStringLiteral(FORECAST_GROUPS),
  atrasado_a_pagar: parseAsBoolean.withDefault(true),
  atrasado_a_receber: parseAsBoolean.withDefault(false),
};

const helper = createDataTableColumnHelper<CashForecastLine>();
const columns = helper.columns([
  helper.display({
    id: "date",
    header: TEXTS.date,
    cell: (info) => <span className="tabular-nums">{lineLabel(info.row.original)}</span>,
  }),
  helper.display({
    id: "receivable",
    header: TEXTS.receivable,
    meta: { align: "right" },
    cell: (info) => <Money value={info.row.original.receivable} />,
  }),
  helper.display({
    id: "payable",
    header: TEXTS.payable,
    meta: { align: "right" },
    cell: (info) => <Money value={info.row.original.payable} />,
  }),
  helper.display({
    id: "balance",
    header: TEXTS.balance,
    meta: { align: "right" },
    cell: (info) => <Money value={info.row.original.balance} className="font-semibold" />,
  }),
]);

function Section({ heading, help, children }: { heading: string; help?: string; children: ReactNode }) {
  const id = useId();
  return (
    <section aria-labelledby={id} className="flex flex-col gap-3">
      <div className="flex flex-col gap-1">
        <h2 id={id} className="text-lg font-semibold">
          {heading}
        </h2>
        {help ? <p className="max-w-prose text-sm text-muted-foreground">{help}</p> : null}
      </div>
      {children}
    </section>
  );
}

function Figure({ label, value, note }: { label: string; value: number; note: string }) {
  return (
    <div className="surface flex flex-col gap-1 p-4">
      <dt className="text-sm text-muted-foreground">{label}</dt>
      <dd className="text-xl font-semibold">
        <Money value={value} />
      </dd>
      <dd className="text-sm text-muted-foreground">{note}</dd>
    </div>
  );
}

function OverdueRow({
  label,
  amount,
  counted,
  onChange,
  link,
}: {
  label: string;
  amount: number;
  counted: boolean;
  onChange: (counted: boolean) => void;
  link: { href: string; label: string };
}) {
  const id = useId();
  return (
    <li className="flex flex-col gap-2 p-4 sm:flex-row sm:items-center sm:justify-between">
      <div className="flex min-h-11 items-center gap-3 md:min-h-10">
        <Switch id={id} checked={counted} onCheckedChange={onChange} />
        <Label htmlFor={id} className="font-normal">
          {label}
        </Label>
      </div>
      <div className="flex flex-wrap items-center gap-x-4 gap-y-1">
        <TextLink href={link.href}>{link.label}</TextLink>
        <Money value={amount} className="font-semibold" />
      </div>
    </li>
  );
}

function ForecastFigures({
  forecast,
  to,
  extra,
  counted,
}: {
  forecast: CashForecast;
  to: string;
  extra: number;
  counted: CountedOverdue;
}) {
  const lowest = forecast.lowest_balance + extra;
  const end = (forecast.lines.at(-1)?.balance ?? forecast.balance) + extra;
  const lowestDay =
    forecast.lowest_on === forecast.today ? "Hoje" : `Em ${formatCalendarDate(forecast.lowest_on)}`;
  const missing = notCounted(forecast, counted);
  const advances = advancesText(forecast.advances);
  return (
    <section aria-label={TEXTS.figures} className="flex flex-col gap-3">
      <dl className="grid gap-3 sm:grid-cols-3">
        <Figure label={TEXTS.today} value={forecast.balance} note="Banco e caixa, sem os cartões" />
        <Figure label={TEXTS.lowest} value={lowest} note={lowestDay} />
        <Figure label={TEXTS.end} value={end} note={`Em ${formatCalendarDate(to)}`} />
      </dl>
      <div className="flex max-w-prose flex-col gap-2 text-sm">
        {advances ? <p>{advances}</p> : null}
        {lowest < 0 ? <p className="font-medium">{TEXTS.short}</p> : null}
        <p>{TEXTS.lowestMeaning}</p>
        {counted.receivable && forecast.overdue.receivable > 0 ? <p>{TEXTS.countingReceivable}</p> : null}
        {missing.length > 0 ? (
          <>
            <p>{TEXTS.notCounted}</p>
            <ul className="list-disc pl-5">
              {missing.map((item) => (
                <li key={item}>{item}</li>
              ))}
            </ul>
          </>
        ) : null}
      </div>
    </section>
  );
}

function Forecast() {
  const [params, setParams] = useQueryStates(forecastParams);
  const from = todayInBrasilia();
  const to = addDays(from, Number(params.prazo ?? "30"));
  const query = useCashForecast({ from, to, group: params.agrupar ?? "day" });
  const canCreate = useCan("title:create");

  if (isForbidden(query.error)) return <ForbiddenState />;

  const forecast = query.data;
  const createLink = canCreate ? <CreateLink href={newTitlePath("payable")}>{TEXTS.newPayable}</CreateLink> : null;

  let content: ReactNode;
  if (query.isPending) {
    content = <LoadingState rows={6} mobileRows={4} />;
  } else if (!forecast) {
    content = <ErrorAlert message={errorMessage(query.error)} onRetry={() => void query.refetch()} />;
  } else {
    const counted = { payable: params.atrasado_a_pagar, receivable: params.atrasado_a_receber };
    const extra = overdueInBalance(forecast.overdue, counted);
    const pending = pendingItems(forecast.pending);
    const { overdue, undone } = forecast;
    content = (
      <div
        aria-busy={query.isPlaceholderData || undefined}
        className={cn("flex flex-col gap-8", query.isPlaceholderData && "opacity-60")}
      >
        {query.isError ? (
          <ErrorAlert message={errorMessage(query.error)} onRetry={() => void query.refetch()} />
        ) : null}
        {forecast.payroll_hidden ? (
          <Alert variant="warning" role="note">
            <TriangleAlert aria-hidden="true" />
            <AlertDescription>{TEXTS.hidden}</AlertDescription>
          </Alert>
        ) : null}
        <ForecastFigures forecast={forecast} to={to} extra={extra} counted={counted} />
        {overdue.payable > 0 || overdue.receivable > 0 ? (
          <Section heading={TEXTS.overdue} help={TEXTS.overdueHelp}>
            <ul className="surface divide-y">
              {overdue.payable > 0 ? (
                <OverdueRow
                  label={TEXTS.countPayable}
                  amount={overdue.payable}
                  counted={params.atrasado_a_pagar}
                  onChange={(counted) => void setParams({ atrasado_a_pagar: counted })}
                  link={{ href: `${FINANCE_PATHS.payables}?situacao=overdue`, label: TEXTS.seePayable }}
                />
              ) : null}
              {overdue.receivable > 0 ? (
                <OverdueRow
                  label={TEXTS.countReceivable}
                  amount={overdue.receivable}
                  counted={params.atrasado_a_receber}
                  onChange={(counted) => void setParams({ atrasado_a_receber: counted })}
                  link={{ href: `${FINANCE_PATHS.receivables}?situacao=overdue`, label: TEXTS.seeReceivable }}
                />
              ) : null}
            </ul>
          </Section>
        ) : null}
        <Section heading={TEXTS.byDate}>
          <DataTable<CashForecastLine>
            caption={TEXTS.caption}
            columns={columns}
            data={forecast.lines.map((line) => ({ ...line, balance: line.balance + extra }))}
            getRowId={(line) => line.from}
            isPending={false}
            empty={<EmptyState icon={CalendarCheck} title={TEXTS.emptyTitle} description={TEXTS.emptyText} />}
            mobileRow={(line) => (
              <div className="flex flex-col gap-2">
                <span className="font-medium tabular-nums">{lineLabel(line)}</span>
                <dl className="grid grid-cols-[1fr_auto] gap-x-3 gap-y-1 text-sm *:even:text-right">
                  <dt className="text-muted-foreground">{TEXTS.receivable}</dt>
                  <dd>
                    <Money value={line.receivable} />
                  </dd>
                  <dt className="text-muted-foreground">{TEXTS.payable}</dt>
                  <dd>
                    <Money value={line.payable} />
                  </dd>
                  <dt>{TEXTS.balance}</dt>
                  <dd>
                    <Money value={line.balance} className="font-semibold" />
                  </dd>
                </dl>
              </div>
            )}
          />
        </Section>
        {pending.length > 0 ? (
          <Section heading={TEXTS.pending} help={TEXTS.pendingHelp}>
            <ul className="flex flex-col gap-2">
              {pending.map((item) => (
                <li key={item.text}>
                  {item.href ? <TextLink href={item.href}>{item.text}</TextLink> : item.text}
                </li>
              ))}
            </ul>
          </Section>
        ) : null}
        {undone.payable > 0 || undone.receivable > 0 ? (
          <Section heading={TEXTS.undone} help={TEXTS.undoneHelp}>
            <dl className="grid max-w-sm grid-cols-[1fr_auto] gap-x-3 gap-y-1 *:even:text-right">
              <dt>{TEXTS.receivable}</dt>
              <dd>
                <Money value={undone.receivable} />
              </dd>
              <dt>{TEXTS.payable}</dt>
              <dd>
                <Money value={undone.payable} />
              </dd>
            </dl>
          </Section>
        ) : null}
      </div>
    );
  }

  return (
    <div className="flex flex-col">
      <PageHeader title={TEXTS.title} primaryAction={createLink} />
      <Alert variant="info" role="note" className="mb-6">
        <Info aria-hidden="true" />
        <AlertDescription>
          <p>
            <strong>{TEXTS.forecastOnly}</strong> {TEXTS.whatCounts}
          </p>
          <p>{TEXTS.whatIsLeftOut}</p>
        </AlertDescription>
      </Alert>
      <div className="mb-6 flex flex-col gap-3 md:flex-row">
        <FilterSelect
          label={TEXTS.days}
          value={params.prazo}
          onChange={(next) => void setParams({ prazo: FORECAST_DAYS.find((each) => each === next) ?? null })}
          options={FORECAST_DAY_OPTIONS}
          allLabel={TEXTS.defaultDays}
        />
        <FilterSelect
          label={TEXTS.group}
          value={params.agrupar}
          onChange={(next) => void setParams({ agrupar: FORECAST_GROUPS.find((each) => each === next) ?? null })}
          options={FORECAST_GROUP_OPTIONS}
          allLabel={TEXTS.defaultGroup}
        />
      </div>
      {content}
    </div>
  );
}

export function CashForecastPage() {
  const canReadTitles = useCan("title:read");
  const canReadAccounts = useCan("account:read");
  return canReadTitles && canReadAccounts ? <Forecast /> : <ForbiddenState />;
}
