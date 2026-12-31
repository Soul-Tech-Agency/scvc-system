import { Info, TriangleAlert } from "lucide-react";
import Link from "next/link";

import { StatusBadge } from "@/components/shared/status-badge";
import { TextLink } from "@/components/shared/text-link";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { formatDate } from "@/lib/formatters";
import { OUTDATED_CLOSING, harvestClosingPath } from "@/lib/records/harvest-closings";

import type { HarvestClosingEntry } from "../api/harvest-closings";

export const HARVEST_CLOSING_ENTRY_TEXTS = {
  close: "Fechar safra",
  view: "Ver o fechamento",
  partial: "Parcial",
  partialTitle: "Havia compras ou vendas sem preço quando a safra foi fechada.",
  kept: "O fechamento guarda os números da safra nesse dia.",
  reopenedBefore: "Esta safra já foi fechada e reaberta antes.",
  history: "Ver o histórico de fechamentos",
};

export function HarvestClosingNotice({ closing, reopened }: Pick<HarvestClosingEntry, "closing" | "reopened">) {
  if (closing) {
    return (
      <Alert variant="info" className="mb-6">
        <Info aria-hidden="true" />
        <AlertTitle className="flex flex-wrap items-center gap-2">
          {`Safra fechada em ${formatDate(closing.closed_at)}`}
          {closing.partial ? (
            <StatusBadge
              variant="warning"
              icon={TriangleAlert}
              label={HARVEST_CLOSING_ENTRY_TEXTS.partial}
              title={HARVEST_CLOSING_ENTRY_TEXTS.partialTitle}
            />
          ) : null}
          {closing.outdated ? (
            <StatusBadge
              variant="warning"
              icon={TriangleAlert}
              label={OUTDATED_CLOSING.label}
              title={OUTDATED_CLOSING.title}
            />
          ) : null}
        </AlertTitle>
        <AlertDescription className="flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
          <p>{HARVEST_CLOSING_ENTRY_TEXTS.kept}</p>
          <Button asChild variant="outline" className="text-foreground">
            <Link href={harvestClosingPath(closing.id)}>{HARVEST_CLOSING_ENTRY_TEXTS.view}</Link>
          </Button>
        </AlertDescription>
      </Alert>
    );
  }
  if (!reopened) return null;
  return (
    <p className="mb-6 flex flex-wrap items-center gap-x-3 text-sm text-muted-foreground">
      {HARVEST_CLOSING_ENTRY_TEXTS.reopenedBefore}
      <TextLink href={harvestClosingPath(reopened.id)} className="max-md:inline-flex max-md:min-h-11 max-md:items-center">
        {HARVEST_CLOSING_ENTRY_TEXTS.history}
      </TextLink>
    </p>
  );
}
