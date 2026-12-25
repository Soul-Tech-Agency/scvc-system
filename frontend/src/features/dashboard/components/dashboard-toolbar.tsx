import { Pencil, Plus, RefreshCw } from "lucide-react";
import Link from "next/link";
import { useId } from "react";

import { ActionsMenu } from "@/components/shared/actions-menu";
import { PendingButton } from "@/components/shared/pending-button";
import { Button } from "@/components/ui/button";
import { formatTime } from "@/lib/formatters";

import { MAX_CARDS } from "../lib/limits";
import { NEW_CARD_PATH } from "../lib/paths";
import { ADD_CARD, EDIT_GRID, FULL_PANEL, PANEL } from "../lib/texts";

export const ADD_CARD_ID = "adicionar-card";
export const EDIT_GRID_ID = "editar-dashboard";

export function DashboardToolbar({
  count,
  evaluatedAt,
  refreshing,
  onRefresh,
  onEdit,
  onOrganize,
  onRestore,
}: {
  count: number;
  evaluatedAt: string | null;
  refreshing: boolean;
  onRefresh: () => void;
  onEdit: () => void;
  onOrganize?: () => void;
  onRestore?: () => void;
}) {
  const fullId = useId();
  const isFull = count >= MAX_CARDS;
  return (
    <div className="flex flex-col gap-2">
      <div className="flex flex-wrap items-center gap-2">
        <p className="text-sm text-muted-foreground tabular-nums sm:mr-auto">{PANEL.count(count)}</p>
        {evaluatedAt ? (
          <time dateTime={evaluatedAt} className="text-sm text-muted-foreground tabular-nums max-sm:mr-auto">
            {PANEL.updatedAt(formatTime(evaluatedAt))}
          </time>
        ) : null}
        <PendingButton
          type="button"
          variant="outline"
          size="sm"
          className="max-md:h-11"
          pending={refreshing}
          pendingLabel={PANEL.refreshing}
          onClick={onRefresh}
        >
          <RefreshCw aria-hidden="true" />
          {PANEL.refresh}
        </PendingButton>
        <Button
          type="button"
          id={EDIT_GRID_ID}
          variant="outline"
          size="sm"
          className="max-lg:hidden"
          onClick={onEdit}
        >
          <Pencil aria-hidden="true" />
          {EDIT_GRID.open}
        </Button>
        <div className="max-sm:order-last max-sm:w-full">
          {isFull ? (
            <Button
              type="button"
              id={ADD_CARD_ID}
              size="sm"
              disabled
              aria-describedby={fullId}
              className="max-md:h-11 max-sm:w-full"
            >
              <Plus aria-hidden="true" />
              {ADD_CARD}
            </Button>
          ) : (
            <Button asChild size="sm" className="max-md:h-11 max-sm:w-full">
              <Link id={ADD_CARD_ID} href={NEW_CARD_PATH}>
                <Plus aria-hidden="true" />
                {ADD_CARD}
              </Link>
            </Button>
          )}
        </div>
        {onOrganize || onRestore ? (
          <ActionsMenu
            label={PANEL.menu}
            entries={[
              ...(onOrganize ? [{ kind: "action" as const, label: PANEL.organize, onSelect: onOrganize }] : []),
              ...(onRestore ? [{ kind: "destructive" as const, label: PANEL.restore, onSelect: onRestore }] : []),
            ]}
          />
        ) : null}
      </div>
      {isFull ? (
        <p id={fullId} className="text-sm text-muted-foreground">
          {FULL_PANEL}
        </p>
      ) : null}
    </div>
  );
}
