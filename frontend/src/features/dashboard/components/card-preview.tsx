"use client";

import { TriangleAlert } from "lucide-react";

import { ErrorAlert } from "@/components/shared/error-state";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";

import type { Card, CardValue, Catalog, LayoutCard } from "../api/types";
import { BUSY, EDITOR, RETRY } from "../lib/texts";
import { spokenValue } from "../lib/value-text";
import { DashboardCard } from "./dashboard-card";

export type PreviewProblem = "busy" | "failed" | "refused";

export function CardPreview({
  card,
  value,
  catalog,
  cards,
  updating,
  problem,
  onRetry,
  className,
}: {
  card: Card | null;
  value: CardValue | undefined;
  catalog: Catalog;
  cards?: readonly LayoutCard[];
  updating: boolean;
  problem: PreviewProblem | null;
  onRetry: () => void;
  className?: string;
}) {
  const isReady = card !== null && value !== undefined && !updating && problem === null;

  const body = () => {
    if (!card || problem === "refused") {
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
        <DashboardCard
          card={card}
          value={value}
          catalog={catalog}
          cards={cards}
          loading={value === undefined}
          dimmed={updating}
          onRetry={onRetry}
        />
        {isReady ? <p className="text-sm text-muted-foreground">{EDITOR.previewNow}</p> : null}
      </>
    );
  };

  return (
    <section
      aria-label={EDITOR.previewRegion}
      aria-busy={(card !== null && updating) || undefined}
      className={className}
    >
      <div className="flex flex-col gap-3 lg:sticky lg:top-20">
        <h2 className="font-medium">{EDITOR.preview}</h2>
        {body()}
        <p role="status" className="sr-only">
          {isReady ? EDITOR.previewAnnounce(spokenValue(card, value, catalog, cards)) : ""}
        </p>
      </div>
    </section>
  );
}
