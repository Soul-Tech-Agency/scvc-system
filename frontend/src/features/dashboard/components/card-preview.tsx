"use client";

import type { Card, CardValue, Catalog } from "../api/types";
import { spokenValue } from "../lib/value-text";
import { DashboardCard } from "./dashboard-card";
import { PreviewPanel, type PreviewProblem } from "./preview-panel";

export function CardPreview({
  card,
  value,
  catalog,
  updating,
  problem,
  onRetry,
  className,
}: {
  card: Card | null;
  value: CardValue | undefined;
  catalog: Catalog;
  updating: boolean;
  problem: PreviewProblem | null;
  onRetry: () => void;
  className?: string;
}) {
  const isReady = card !== null && value !== undefined && !updating && problem === null;
  return (
    <PreviewPanel
      ready={card !== null}
      updating={updating}
      problem={problem}
      spoken={isReady ? spokenValue(card, value, catalog) : null}
      onRetry={onRetry}
      className={className}
    >
      {card ? (
        <DashboardCard
          card={card}
          value={value}
          catalog={catalog}
          loading={value === undefined}
          dimmed={updating}
          onRetry={onRetry}
        />
      ) : null}
    </PreviewPanel>
  );
}
