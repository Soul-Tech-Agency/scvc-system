"use client";

import { TriangleAlert } from "lucide-react";
import type { ReactNode } from "react";

import { ErrorAlert } from "@/components/shared/error-state";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";

import type { ChartCard as ChartCardData, ChartValue } from "../api/chart-types";
import type { Card, CardValue, Catalog, LayoutCard } from "../api/types";
import { chartNames } from "../lib/chart-requests";
import { chartSentence, emptyText, unavailableText } from "../lib/chart-text";
import { isKnownChartValue } from "../lib/known-chart";
import { BUSY, CARD, EDITOR, RETRY } from "../lib/texts";
import { spokenValue } from "../lib/value-text";
import { ChartCard } from "./chart-card";
import { DashboardCard } from "./dashboard-card";

export type PreviewProblem = "busy" | "failed" | "refused";

function PreviewFrame({
  isWaiting,
  updating,
  isReady,
  spoken,
  problem,
  onRetry,
  className,
  bare = false,
  children,
}: {
  isWaiting: boolean;
  updating: boolean;
  isReady: boolean;
  spoken: string;
  problem: PreviewProblem | null;
  onRetry: () => void;
  className?: string;
  bare?: boolean;
  children: ReactNode;
}) {
  const body = () => {
    if (isWaiting || problem === "refused") {
      return <p className="text-sm text-muted-foreground">{EDITOR.previewWaiting}</p>;
    }
    if (problem === "busy") {
      return (
        <Alert variant="warning" role="status">
          <TriangleAlert aria-hidden="true" />
          <AlertDescription className="flex flex-col items-start gap-3">
            <p>{BUSY}</p>
            <Button type="button" variant="outline" className="text-foreground" onClick={onRetry}>
              {RETRY}
            </Button>
          </AlertDescription>
        </Alert>
      );
    }
    if (problem === "failed") return <ErrorAlert message={EDITOR.previewFailed} onRetry={onRetry} />;
    return (
      <>
        {children}
        {isReady && !bare ? <p className="text-sm text-muted-foreground">{EDITOR.previewNow}</p> : null}
      </>
    );
  };

  return (
    <section
      aria-label={EDITOR.previewRegion}
      aria-busy={(!isWaiting && updating) || undefined}
      className={className}
    >
      <div className="flex flex-col gap-3 lg:sticky lg:top-20">
        {bare ? null : <h2 className="font-medium">{EDITOR.preview}</h2>}
        {body()}
        <p role="status" className="sr-only">
          {isReady ? EDITOR.previewAnnounce(spoken) : ""}
        </p>
      </div>
    </section>
  );
}

type PreviewProps = {
  updating: boolean;
  problem: PreviewProblem | null;
  onRetry: () => void;
  className?: string;
  bare?: boolean;
};

export function CardPreview({
  card,
  value,
  catalog,
  cards,
  ...frame
}: PreviewProps & {
  card: Card | null;
  value: CardValue | undefined;
  catalog: Catalog;
  cards?: readonly LayoutCard[];
}) {
  const isReady = card !== null && value !== undefined && !frame.updating && frame.problem === null;
  return (
    <PreviewFrame
      {...frame}
      isWaiting={card === null}
      isReady={isReady}
      spoken={isReady ? spokenValue(card, value, catalog, cards) : ""}
    >
      {card ? (
        <DashboardCard
          card={card}
          value={value}
          catalog={catalog}
          cards={cards}
          loading={value === undefined}
          dimmed={frame.updating}
          onRetry={frame.onRetry}
        />
      ) : null}
    </PreviewFrame>
  );
}

function spokenChart(card: ChartCardData, value: ChartValue): string {
  if (!isKnownChartValue(card, value)) return CARD.unsupported;
  if (value.state === "no_permission") return CARD.noPermission;
  if (value.state === "unavailable") return unavailableText(card, value.reason?.code);
  if (value.state !== "ok" || !value.chart) return CARD.failed;
  return value.chart.empty ? emptyText(card, value.chart) : chartSentence(card, value.chart);
}

export function ChartPreview({
  card,
  value,
  catalog,
  ...frame
}: PreviewProps & { card: ChartCardData | null; value: ChartValue | undefined; catalog: Catalog }) {
  const isReady = card !== null && value !== undefined && !frame.updating && frame.problem === null;
  return (
    <PreviewFrame
      {...frame}
      isWaiting={card === null}
      isReady={isReady}
      spoken={isReady ? spokenChart(card, value) : ""}
    >
      {card ? (
        <ChartCard
          card={card}
          value={value}
          names={chartNames(card, catalog)}
          dimmed={frame.updating && value !== undefined}
          onRetry={frame.onRetry}
          retrying={frame.updating && value !== undefined}
          bare={frame.bare}
        />
      ) : null}
    </PreviewFrame>
  );
}
