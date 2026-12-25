import { Ban, CalendarOff, Lock, TriangleAlert, type LucideIcon } from "lucide-react";
import Link from "next/link";
import type { ReactNode } from "react";

import { PendingButton } from "@/components/shared/pending-button";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import { cn } from "@/lib/utils";

import type { Card, CardValue, Catalog } from "../api/types";
import { mixedUnitsText } from "../lib/figure";
import { filterWords } from "../lib/filter-words";
import type { Place } from "../lib/grid/geometry";
import { mayHaveLines } from "../lib/grid/placed-cards";
import { isKnownValue } from "../lib/known-value";
import { editCardPath } from "../lib/paths";
import { CARD, RETRY } from "../lib/texts";
import { stateText } from "../lib/value-text";
import { CardFrame, CLAMPED } from "./card-frame";
import { CardFigure } from "./card-value";
import { UnsupportedBody } from "./unsupported-card";

const STATE_ICONS: Partial<Record<CardValue["state"], LucideIcon>> = {
  no_permission: Lock,
  unavailable: Ban,
  no_current_harvest: CalendarOff,
  failed: TriangleAlert,
  too_large: TriangleAlert,
};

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
  const Icon = STATE_ICONS[value.state] ?? TriangleAlert;
  return (
    <>
      <div data-card-item="" className="flex items-start gap-2">
        <Icon aria-hidden="true" className="mt-0.5 size-4 shrink-0 text-muted-foreground" />
        <p data-card-clamp="" className="lg:line-clamp-(--state-lines)">
          {main}
        </p>
      </div>
      {help ? (
        <p data-card-item="" className="pt-1 pl-6 text-muted-foreground">
          {help}
        </p>
      ) : null}
    </>
  );
}

function Words({ card, value, catalog }: { card: Card; value: CardValue | undefined; catalog?: Catalog }) {
  const { readout, lines } = filterWords(card, value, catalog);
  return [readout, ...lines].filter(Boolean).map((line) => (
    <p key={line} {...CLAMPED} className={cn(CLAMPED.className, "text-sm wrap-anywhere text-muted-foreground")}>
      {line}
    </p>
  ));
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
  place?: Place;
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
  place,
}: DashboardCardProps) {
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
  const isUnsupported = shown !== null && !isKnownValue(shown);
  const units = !isUnsupported && shown?.state === "ok" ? mixedUnitsText(shown, card, catalog) : null;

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
    <CardFrame
      id={card.id}
      title={card.title}
      menu={menu}
      busy={retrying}
      dimmed={dimmed}
      place={place}
      action={shown && !isUnsupported ? actionFor(shown.state) : null}
    >
      {shown === null ? (
        <LoadingBody card={card} />
      ) : isUnsupported ? (
        <UnsupportedBody />
      ) : shown.state === "ok" ? (
        <CardFigure card={card} value={shown} catalog={catalog} />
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
      {!isUnsupported && (shown === null || shown.state === "ok" || shown.state === "division_by_zero") ? (
        <Words card={card} value={value} catalog={catalog} />
      ) : null}
    </CardFrame>
  );
}
