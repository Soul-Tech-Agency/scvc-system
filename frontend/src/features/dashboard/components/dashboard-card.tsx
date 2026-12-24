import { Ban, CalendarOff, Lock, TriangleAlert, type LucideIcon } from "lucide-react";
import Link from "next/link";
import type { ReactNode } from "react";

import { PendingButton } from "@/components/shared/pending-button";
import { Button } from "@/components/ui/button";
import { Card as CardBox, CardAction, CardContent, CardHeader } from "@/components/ui/card";
import { Skeleton } from "@/components/ui/skeleton";
import { cn } from "@/lib/utils";

import type { Card, CardValue, Catalog } from "../api/types";
import { mixedUnitsText } from "../lib/figure";
import { filterWords } from "../lib/filter-words";
import { cardTitleId } from "../lib/focus-card";
import { isMetric } from "../lib/leaves";
import { editCardPath } from "../lib/paths";
import { CURRENT_HARVEST } from "../lib/rows";
import { CARD, RETRY } from "../lib/texts";
import { stateText } from "../lib/value-text";
import { CardFigure } from "./card-value";

const STATE_ICONS: Partial<Record<CardValue["state"], LucideIcon>> = {
  no_permission: Lock,
  unavailable: Ban,
  no_current_harvest: CalendarOff,
  failed: TriangleAlert,
  too_large: TriangleAlert,
};

function mayHaveLines(card: Card): boolean {
  if (!isMetric(card.formula)) return false;
  const { harvest, season } = card.formula.params ?? {};
  return harvest === CURRENT_HARVEST && season === undefined;
}

function LoadingBody({ card }: { card: Card }) {
  return (
    <div className="flex flex-col gap-2">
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

function StateBody({
  card,
  value,
  catalog,
  action,
}: {
  card: Card;
  value: CardValue;
  catalog?: Catalog;
  action: ReactNode;
}) {
  const { main, help } = stateText(card, value, catalog);
  if (value.state === "division_by_zero") {
    return (
      <div className="flex flex-col gap-1">
        <p className="text-3xl font-semibold">
          <span aria-hidden="true">—</span>
          <span className="sr-only">{CARD.noValue}</span>
        </p>
        <p>{main}</p>
      </div>
    );
  }
  const Icon = STATE_ICONS[value.state] ?? TriangleAlert;
  return (
    <div className="flex flex-col items-start gap-3">
      <div className="flex items-start gap-2">
        <Icon aria-hidden="true" className="mt-0.5 size-4 shrink-0 text-muted-foreground" />
        <div className="flex flex-col gap-1">
          <p>{main}</p>
          {help ? <p className="text-muted-foreground">{help}</p> : null}
        </div>
      </div>
      {action}
    </div>
  );
}

function Words({ card, value, catalog }: { card: Card; value: CardValue | undefined; catalog?: Catalog }) {
  const { readout, lines } = filterWords(card, value, catalog);
  if (!readout && lines.length === 0) return null;
  return (
    <div className="flex flex-col text-sm text-muted-foreground">
      {readout ? (
        <p className="line-clamp-3 wrap-anywhere" title={readout}>
          {readout}
        </p>
      ) : null}
      {lines.map((line) => (
        <p key={line} className="wrap-anywhere">
          {line}
        </p>
      ))}
    </div>
  );
}

export type DashboardCardProps = {
  card: Card;
  value?: CardValue;
  catalog?: Catalog;
  loading?: boolean;
  dimmed?: boolean;
  menu?: ReactNode;
  onRetry?: () => void;
  retrying?: boolean;
  canEdit?: boolean;
  className?: string;
};

export function DashboardCard({
  card,
  value,
  catalog,
  loading = false,
  dimmed = false,
  menu,
  onRetry,
  retrying = false,
  canEdit = false,
  className,
}: DashboardCardProps) {
  const titleId = cardTitleId(card.id);
  const shown: CardValue | null = loading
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
  const units = shown?.state === "ok" ? mixedUnitsText(shown, card, catalog) : null;

  const actionFor = (state: CardValue["state"]) => {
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
  };

  return (
    <section aria-labelledby={titleId} aria-busy={retrying || undefined} className={cn("min-w-0", className)}>
      <CardBox size="sm" className="h-full border shadow-none ring-0">
        <CardHeader>
          <h3
            id={titleId}
            tabIndex={-1}
            title={card.title}
            className="line-clamp-2 rounded-sm text-sm font-medium wrap-anywhere outline-none focus-visible:ring-2 focus-visible:ring-ring"
          >
            {card.title}
          </h3>
          {menu ? <CardAction className="-mt-2 -mr-2">{menu}</CardAction> : null}
        </CardHeader>
        <CardContent className={cn(dimmed && "opacity-60")}>
          {shown === null ? (
            <LoadingBody card={card} />
          ) : shown.state === "ok" ? (
            <CardFigure card={card} value={shown} catalog={catalog} />
          ) : (
            <StateBody card={card} value={shown} catalog={catalog} action={actionFor(shown.state)} />
          )}
          {shown === null || shown.state === "ok" || shown.state === "division_by_zero" ? (
            <Words card={card} value={value} catalog={catalog} />
          ) : null}
          {units ? (
            <p className="flex items-start gap-2 text-sm text-warning">
              <TriangleAlert aria-hidden="true" className="mt-0.5 size-4 shrink-0" />
              <span>{CARD.mixedUnits(units)}</span>
            </p>
          ) : null}
        </CardContent>
      </CardBox>
    </section>
  );
}
