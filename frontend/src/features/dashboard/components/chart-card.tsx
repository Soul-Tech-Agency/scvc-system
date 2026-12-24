import { Ban, Lock, TriangleAlert, type LucideIcon } from "lucide-react";
import Link from "next/link";
import type { ReactNode, Ref } from "react";

import { PendingButton } from "@/components/shared/pending-button";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import { cn } from "@/lib/utils";

import type { ChartProblem } from "../api/charts";
import type { Catalog, ChartCard as Card, ChartData, ChartValue } from "../api/types";
import { chartSentence, chartSubtitle, noteTexts } from "../lib/chart-text";
import { CHART_DEFINITIONS, rowsOf } from "../lib/charts";
import { isKnownChartValue } from "../lib/known-chart";
import { editCardPath } from "../lib/paths";
import { BUSY, CARD, CHART, EMPTY_CHARTS, RETRY } from "../lib/texts";
import { CardFrame } from "./card-frame";
import { ChartBars } from "./chart-bars";
import { ChartColumns, PLOT_AND_TABLE, plotStyle } from "./chart-columns";
import { UnsupportedBody } from "./unsupported-card";

const BAR_WIDTHS = ["w-11/12", "w-3/4", "w-3/5", "w-1/2", "w-2/5", "w-1/4", "w-1/5", "w-1/6"];

function Notes({ texts }: { texts: readonly string[] }) {
  if (texts.length === 0) return null;
  return (
    <div className="flex flex-col gap-0.5 text-sm text-muted-foreground">
      {texts.map((text) => (
        <p key={text}>{text}</p>
      ))}
    </div>
  );
}

function LoadingChart({ card, catalog }: { card: Card; catalog: Catalog | undefined }) {
  const { shape, notes } = CHART_DEFINITIONS[card.ready.chart];
  const rows = Array.from({ length: rowsOf(card.ready) }, (_, index) => index);
  return (
    <>
      <p className="text-sm text-muted-foreground">{CHART.loading}</p>
      {shape === "bars" ? (
        <div className="flex flex-col">
          {rows.map((row) => (
            <div key={row} className="flex h-12 items-center @min-[560px]:h-8">
              <Skeleton className={cn("h-4.5 motion-reduce:animate-none", BAR_WIDTHS[row])} />
            </div>
          ))}
        </div>
      ) : (
        <div className={PLOT_AND_TABLE} style={plotStyle(rows.length)}>
          <Skeleton className="my-5 h-37 motion-reduce:animate-none @min-[560px]:h-(--plot)" />
          <div className="flex flex-col pt-7 @min-[560px]:min-w-62 @min-[800px]:min-w-90">
            {rows.map((row) => (
              <div key={row} className="flex h-8 items-center">
                <Skeleton className="h-4.5 w-full motion-reduce:animate-none" />
              </div>
            ))}
          </div>
        </div>
      )}
      <Notes texts={noteTexts(notes, card, catalog)} />
    </>
  );
}

function StateBody({
  icon: Icon,
  text,
  help,
  action,
}: {
  icon: LucideIcon;
  text: string;
  help?: string;
  action?: ReactNode;
}) {
  return (
    <div className="flex flex-col items-start gap-3">
      <div className="flex items-start gap-2">
        <Icon aria-hidden="true" className="mt-0.5 size-4 shrink-0 text-muted-foreground" />
        <div className="flex flex-col gap-1">
          <p>{text}</p>
          {help ? <p className="text-muted-foreground">{help}</p> : null}
        </div>
      </div>
      {action}
    </div>
  );
}

function DrawnChart({ card, chart, catalog }: { card: Card; chart: ChartData; catalog: Catalog | undefined }) {
  const subtitle = chartSubtitle(card, chart, catalog);
  return (
    <>
      {subtitle ? <p className="-mt-2 text-sm wrap-anywhere text-muted-foreground">{subtitle}</p> : null}
      {chart.empty ? (
        <p>{EMPTY_CHARTS[card.ready.chart]}</p>
      ) : (
        <>
          <p className="sr-only">{chartSentence(card, chart)}</p>
          {chart.shape === "columns" ? (
            <ChartColumns card={card} chart={chart} catalog={catalog} />
          ) : (
            <ChartBars card={card} chart={chart} />
          )}
        </>
      )}
      <Notes texts={noteTexts(chart.notes, card, catalog, chart.empty)} />
    </>
  );
}

export function ChartCard({
  card,
  value,
  problem = null,
  catalog,
  dimmed = false,
  menu,
  onRetry,
  retrying = false,
  canEdit = false,
  className,
  ref,
}: {
  card: Card;
  value: ChartValue | undefined;
  problem?: ChartProblem | null;
  catalog?: Catalog;
  dimmed?: boolean;
  menu?: ReactNode;
  onRetry?: () => void;
  retrying?: boolean;
  canEdit?: boolean;
  className?: string;
  ref?: Ref<HTMLElement>;
}) {
  const retry = onRetry ? (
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
  ) : null;

  const body = () => {
    if (problem) {
      return <StateBody icon={TriangleAlert} text={problem === "busy" ? BUSY : CARD.failed} action={retry} />;
    }
    if (!value) return <LoadingChart card={card} catalog={catalog} />;
    if (!isKnownChartValue(card, value)) return <UnsupportedBody />;
    if (value.state === "ok" && value.chart) {
      return <DrawnChart card={card} chart={value.chart} catalog={catalog} />;
    }
    if (value.state === "no_permission") {
      return <StateBody icon={Lock} text={CARD.noPermission} help={CARD.noPermissionHelp} />;
    }
    if (value.state === "unavailable") {
      const edit = canEdit ? (
        <Button asChild variant="outline" size="sm" className="max-md:h-11">
          <Link href={editCardPath(card.id)}>{CARD.edit}</Link>
        </Button>
      ) : null;
      return <StateBody icon={Ban} text={CARD.recordGone} action={edit} />;
    }
    return <StateBody icon={TriangleAlert} text={CARD.failed} action={retry} />;
  };

  return (
    <CardFrame
      ref={ref}
      id={card.id}
      title={card.title}
      menu={menu}
      busy={retrying || (!value && !problem)}
      dimmed={dimmed}
      large
      className={className}
    >
      <div className="@container flex flex-col gap-3">{body()}</div>
    </CardFrame>
  );
}
