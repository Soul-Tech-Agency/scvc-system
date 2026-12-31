import { Ban, CalendarOff, CircleHelp, Lock, TriangleAlert, type LucideIcon } from "lucide-react";
import Link from "next/link";
import type { ReactNode } from "react";

import { PendingButton } from "@/components/shared/pending-button";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import { cn } from "@/lib/utils";

import type { NumberHistory } from "../api/chart-types";
import type { Card, CardValue, Catalog, LayoutCard } from "../api/types";
import { mixedUnitsText, productUnitOf } from "../lib/figure";
import { filterWords } from "../lib/filter-words";
import type { Size } from "../lib/grid/geometry";
import { mayHaveLines } from "../lib/grid/placed-cards";
import { isKnownHistory } from "../lib/known-chart";
import { isKnownValue } from "../lib/known-value";
import { hasPastValues, numberModel, showsHistory } from "../lib/number-model";
import { editCardPath } from "../lib/paths";
import { CARD, CHART_NOTES, EDITOR, RETRY } from "../lib/texts";
import { stateText } from "../lib/value-text";
import { CardFrame, CLAMPED } from "./card-frame";
import { CardFigure } from "./card-value";
import { ChartLine, StaleTime } from "./chart-lines";
import { drawnMonths, HistoryLines, WholeHistory } from "./number-history";
import { STATE_ICON, STATE_TEXT, UnsupportedBody } from "./unsupported-card";

const STATE_ICONS: Partial<Record<CardValue["state"], LucideIcon>> = {
  no_permission: Lock,
  unavailable: Ban,
  no_current_harvest: CalendarOff,
  failed: TriangleAlert,
  too_large: TriangleAlert,
};

const ANSWERED: readonly CardValue["state"][] = ["ok", "no_permission"];

function LoadingBody({ card }: { card: Card }) {
  return (
    <div data-card-item="" className="flex flex-col gap-2">
      <span className="sr-only">{CARD.loading}</span>
      {mayHaveLines(card) ? (
        <>
          <Skeleton className="h-6 w-full motion-reduce:animate-none" />
          <Skeleton className="h-6 w-full motion-reduce:animate-none" />
        </>
      ) : (
        <Skeleton className="h-9 w-40 max-w-full motion-reduce:animate-none" />
      )}
    </div>
  );
}

export function StateLines({
  icon: Icon,
  main,
  help = null,
}: {
  icon: LucideIcon;
  main: string;
  help?: string | null;
}) {
  return (
    <>
      <div data-card-item="" className="@container/state flex items-start gap-2">
        <Icon aria-hidden="true" className={STATE_ICON} />
        <p data-card-clamp="" className={STATE_TEXT}>
          {main}
        </p>
      </div>
      {help ? (
        <p data-card-item="" className="pt-1 pl-6 hyphens-auto text-muted-foreground wrap-anywhere">
          {help}
        </p>
      ) : null}
    </>
  );
}

function StateBody({ card, value, catalog }: { card: Card; value: CardValue; catalog?: Catalog }) {
  const { main, help } = stateText(card, value, catalog);
  if (value.state === "division_by_zero") {
    return (
      <>
        <p data-card-item="" className="text-3xl font-semibold">
          <span aria-hidden="true">—</span>
          <span className="sr-only">{CARD.noValue}</span>
        </p>
        <p data-card-item="">{main}</p>
      </>
    );
  }
  return <StateLines icon={STATE_ICONS[value.state] ?? TriangleAlert} main={main} help={help} />;
}

function Words({ lines }: { lines: readonly string[] }) {
  return lines.map((line) => (
    <p key={line} {...CLAMPED} className={cn(CLAMPED.className, "text-sm wrap-anywhere text-muted-foreground")}>
      {line}
    </p>
  ));
}

export function stateAction(
  state: CardValue["state"],
  {
    card,
    canEdit,
    onRetry,
    retrying,
  }: { card: Pick<Card, "id" | "title">; canEdit: boolean; onRetry?: () => void; retrying: boolean },
) {
  if (state === "unavailable" && canEdit) {
    return (
      <Button asChild variant="outline" size="sm" className="max-md:h-11">
        <Link href={editCardPath(card.id)}>{CARD.edit}</Link>
      </Button>
    );
  }
  if (state === "failed" && onRetry) {
    return (
      <PendingButton
        type="button"
        variant="outline"
        size="sm"
        className="max-md:h-11"
        pending={retrying}
        pendingLabel={CARD.retrying}
        aria-label={retrying ? undefined : CARD.retryName(card.title)}
        onClick={onRetry}
      >
        {RETRY}
      </PendingButton>
    );
  }
  return null;
}

export type DashboardCardProps = {
  card: Card;
  value?: CardValue;
  catalog?: Catalog;
  cards?: readonly LayoutCard[];
  loading?: boolean;
  isIncomplete?: boolean;
  dimmed?: boolean;
  menu?: ReactNode;
  onRetry?: () => void;
  retrying?: boolean;
  canEdit?: boolean;
  place?: Size;
  history?: { answer?: NumberHistory; failed?: boolean; staleSince?: string | null; retrying?: boolean; onRetry?: () => void };
};

export function DashboardCard({
  card,
  value,
  catalog,
  cards,
  loading = false,
  isIncomplete = false,
  dimmed = false,
  menu,
  onRetry,
  retrying = false,
  canEdit = false,
  place,
  history,
}: DashboardCardProps) {
  const shown: CardValue | null = loading || isIncomplete
    ? null
    : (value ?? {
        id: card.id,
        state: "failed",
        value: null,
        unit: null,
        warnings: [],
        harvests: [],
        lines: null,
        reason: null,
      });
  const isUnsupported = shown !== null && !isKnownValue(shown);
  const units = !isUnsupported && shown?.state === "ok" ? mixedUnitsText(shown, card, catalog, cards) : null;
  const warns = (warning: CardValue["warnings"][number]["code"]) =>
    !isUnsupported && shown?.state === "ok" && shown.warnings.some(({ code }) => code === warning);
  const isPayrollHidden = warns("payroll_hidden");
  const isByValueLeftOut = warns("contracts_by_value_left_out");
  const hasNotice = units !== null || isPayrollHidden || isByValueLeftOut;
  const model = place && history ? numberModel(place, hasPastValues(card, catalog, cards), card.model) : null;
  const hasHistory = !isUnsupported && showsHistory(model, shown);
  const answer = history?.answer;
  const isHistoryFailed =
    history?.failed === true || (answer !== undefined && (!isKnownHistory(answer) || !ANSWERED.includes(answer.state)));
  const chart =
    hasHistory && model === "number_chart" && !isHistoryFailed && answer?.chart
      ? drawnMonths(answer.chart, answer.value === shown?.value)
      : null;
  const figure = { unit: shown?.unit ?? null, format: card.format, productUnit: productUnitOf(card, catalog, cards) };
  const action = () => {
    if (!shown || isUnsupported) return null;
    if (hasHistory && isHistoryFailed) {
      return stateAction("failed", { card, canEdit, onRetry: history?.onRetry, retrying: history?.retrying === true });
    }
    return stateAction(shown.state, { card, canEdit, onRetry, retrying });
  };
  const { readout, lines } = filterWords(card, value, catalog, cards);
  const words = [readout, ...lines].filter((line): line is string => Boolean(line));
  const isBare = place !== undefined && card.model === "number" && !mayHaveLines(card);
  const today = (
    <>
      {shown?.state === "ok" ? <CardFigure card={card} value={shown} catalog={catalog} cards={cards} /> : null}
      <Words lines={words} />
    </>
  );

  return (
    <CardFrame
      id={card.id}
      title={card.title}
      menu={menu}
      busy={retrying}
      dimmed={dimmed}
      place={place}
      action={action()}
      details={
        chart && !chart.empty && shown
          ? {
              always: true,
              content: (
                <>
                  {today}
                  <WholeHistory card={card} figure={figure} chart={chart} />
                </>
              ),
            }
          : isBare && shown?.state === "ok" && words.length > (hasNotice ? 0 : 1)
            ? { always: true, content: today }
            : undefined
      }
    >
      {isIncomplete ? (
        <StateLines icon={CircleHelp} main={EDITOR.previewWaiting} />
      ) : shown === null ? (
        <LoadingBody card={card} />
      ) : isUnsupported ? (
        <UnsupportedBody />
      ) : shown.state === "ok" ? (
        <CardFigure card={card} value={shown} catalog={catalog} cards={cards} />
      ) : (
        <StateBody card={card} value={shown} catalog={catalog} />
      )}
      {units ? (
        <p data-card-item="" className="flex items-start gap-2 pt-1 text-sm text-warning">
          <TriangleAlert aria-hidden="true" className="mt-0.5 size-4 shrink-0" />
          <span data-card-clamp="" className="lg:line-clamp-(--lines)">
            {CARD.mixedUnits(units)}
          </span>
        </p>
      ) : null}
      {isPayrollHidden ? <ChartLine>{CHART_NOTES.payroll_hidden}</ChartLine> : null}
      {isByValueLeftOut ? <ChartLine>{CARD.byValueLeftOut}</ChartLine> : null}
      {!isIncomplete && !isUnsupported && (shown === null || shown.state === "ok" || shown.state === "division_by_zero") ? (
        <Words lines={isBare ? words.slice(0, hasNotice ? 0 : 1) : words} />
      ) : null}
      {hasHistory && shown ? (
        <>
          <StaleTime since={history?.staleSince} />
          <HistoryLines card={card} value={shown} figure={figure} model={model} answer={answer} failed={isHistoryFailed} />
        </>
      ) : null}
    </CardFrame>
  );
}
