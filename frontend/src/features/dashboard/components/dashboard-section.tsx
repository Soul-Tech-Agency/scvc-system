"use client";

import { Info, TriangleAlert } from "lucide-react";
import { useEffect, useRef, useState } from "react";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { ErrorAlert } from "@/components/shared/error-state";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { useActiveCompany } from "@/lib/account/active-company-context";
import { isForbidden } from "@/lib/account/refresh-permissions";
import { errorMessage, isApiError, isHandledByTheShell } from "@/lib/api/api-error";
import { formatTime } from "@/lib/formatters";
import { visibleNavigation } from "@/lib/navigation";
import { notify } from "@/lib/notify";

import {
  isBusy,
  isConflict,
  useCatalog,
  useDashboard,
  useDashboardCache,
  useDashboardValues,
  useReadyDashboard,
  useRestoreDashboard,
  useSaveDashboard,
} from "../api/dashboard";
import type { CardValue, Dashboard, DashboardValues, LayoutCard, LayoutInput } from "../api/types";
import { chartRequests, needsNames } from "../lib/chart-requests";
import { needsCatalog } from "../lib/filter-words";
import { cardTitleId, takeCardFocus } from "../lib/focus-card";
import { cardsInPlace, inPhoneOrder, type CardInPlace } from "../lib/grid/placed-cards";
import { isKnownCard } from "../lib/known-card";
import { isKnownValue } from "../lib/known-value";
import { cardsUsing } from "../lib/references";
import {
  BUSY,
  CONFLICT,
  LAYOUT_FAILED,
  PANEL,
  READY,
  REMOVE,
  RESTORE,
  RETRY,
} from "../lib/texts";
import { useChartQueue } from "../lib/use-chart-queue";
import { focusElement, useNextFocus, type FindTarget } from "../lib/use-next-focus";
import { useWideGrid } from "../lib/use-wide-grid";
import { ConflictDialog } from "./conflict-dialog";
import { DashboardGrid, DashboardGridSkeleton } from "./dashboard-grid";
import { ADD_CARD_ID, DashboardToolbar, EDIT_GRID_ID } from "./dashboard-toolbar";
import { EditGrid, SAVE_EDIT_ID } from "./edit-grid";
import { EmptyPanel, type EmptyPanelState } from "./empty-panel";
import { RemoveCardDialog } from "./remove-card-dialog";

const HEADING_ID = "cards-do-dashboard";

function findCardMenu(cardId: string): HTMLElement | null {
  const card = document.getElementById(cardTitleId(cardId))?.closest("section");
  return card?.querySelector<HTMLElement>('button[aria-haspopup="menu"]') ?? null;
}

export function DashboardSection({ onForbidden }: { onForbidden: () => void }) {
  const active = useActiveCompany();
  const canRead =
    !!active &&
    visibleNavigation(active.company.kind, active.membership).some((group) => group.id === "summary");
  const layout = useDashboard();
  const cache = useDashboardCache();
  const placed = cardsInPlace(layout.data?.cards ?? []);
  const cards = placed.map(({ card }) => card);
  const isWide = useWideGrid();
  const seen = isWide ? placed : inPhoneOrder(placed);
  const hasCards = cards.length > 0;
  const values = useDashboardValues(hasCards);
  const [editing, setEditing] = useState<Dashboard | null>(null);
  const [drafted, setDrafted] = useState<readonly CardInPlace[] | null>(null);
  const [editValues, setEditValues] = useState<DashboardValues>();
  if (editing && values.data && values.data !== editValues && values.data.version <= editing.version) setEditValues(values.data);
  const shownValues = editing ? editValues : values.data;
  const shown = editing && drafted ? drafted : placed;
  const shownCards = shown.map(({ card }) => card);
  const wantsNames = shown.some((item) => {
    const { card } = item;
    if (needsNames(item, shownCards)) return true;
    const value = shownValues?.cards.find((item) => item.id === card.id);
    return isKnownCard(card) && (!value || isKnownValue(value)) && needsCatalog(card, value);
  });
  const catalog = useCatalog(wantsNames);
  const save = useSaveDashboard();
  const restore = useRestoreDashboard();

  const [isOpen, setIsOpen] = useState(false);
  const [fillFrom, setFillFrom] = useState<number | null>(null);
  if (!isOpen && !layout.isFetching && (hasCards || layout.isSuccess)) {
    setIsOpen(true);
    if (!hasCards) setFillFrom(layout.data?.version ?? null);
  }
  const ready = useReadyDashboard(canRead ? fillFrom : null);

  const [editError, setEditError] = useState<{ message: string; canRetry: boolean } | null>(null);
  const [removing, setRemoving] = useState<{ card: LayoutCard; cards: readonly LayoutCard[]; open: boolean } | null>(null);
  const [restoring, setRestoring] = useState(false);
  const [refreshing, setRefreshing] = useState(false);
  const [keepsOld, setKeepsOld] = useState(false);
  const [isNoticeClosed, setIsNoticeClosed] = useState(false);
  const [conflict, setConflict] = useState<{ message: string; edit?: boolean } | null>(null);

  const section = useRef<HTMLElement>(null);
  const afterDialog = useRef<FindTarget | null>(null);
  const goesBackToEdit = useRef(false);
  const focusNext = useNextFocus();
  const findHeading: FindTarget = () => document.getElementById(HEADING_ID);
  const findMenu: FindTarget = () =>
    section.current?.querySelector<HTMLElement>(`button[aria-label="${PANEL.menu}"]`);
  const findEmptyHeading: FindTarget = () => {
    const heading = section.current?.querySelector<HTMLElement>("h3");
    heading?.setAttribute("tabindex", "-1");
    return heading;
  };

  useEffect(() => {
    const cardId = takeCardFocus();
    if (cardId) focusNext(() => document.getElementById(cardTitleId(cardId)));
  }, [focusNext]);

  const reload = async () => {
    const current = await cache.reloadLayout();
    if (current.cards.length > 0) void values.refetch();
    else setFillFrom(null);
  };
  const reloadGone = () => void reload().catch(() => notify.error(LAYOUT_FAILED));

  const layoutVersion = layout.data?.version ?? 0;
  const charts = useChartQueue(chartRequests(shown, cards, shownValues, catalog.data), {
    values: shownValues,
    isReadingValues: values.isFetching,
    layoutVersion,
    drawnIn: editing ? "editing" : "page",
    onGone: reloadGone,
  });
  const evaluatedAt = [values.data?.evaluated_at ?? "", ...charts.evaluatedAt].filter(Boolean).sort().at(0) ?? null;

  const { refetch: refetchLayout } = layout;
  const isBehind =
    layout.data !== undefined && (charts.isBehind || (values.data !== undefined && values.data.version > layoutVersion));
  useEffect(() => {
    if (isBehind) void refetchLayout();
  }, [isBehind, refetchLayout]);

  const refresh = async () => {
    setRefreshing(true);
    setKeepsOld(true);
    charts.askAgain();
    const result = await values.refetch();
    setRefreshing(false);
    if (result.isError && !isHandledByTheShell(result.error)) notify.error(PANEL.refreshFailed);
  };

  const settleWrite = (error: unknown): boolean => {
    if (isConflict(error)) {
      setConflict({ message: errorMessage(error) });
      return true;
    }
    if (isForbidden(error)) {
      onForbidden();
      return true;
    }
    return false;
  };

  const focusAfterDialog = (event: Event) => {
    const find = afterDialog.current;
    if (!find) return;
    afterDialog.current = null;
    event.preventDefault();
    focusElement(find());
  };

  const stayPut: FindTarget = () => null;

  const removeCard = async (card: LayoutCard) => {
    if (!layout.data) return;
    const next = seen[seen.findIndex(({ id }) => id === card.id) + 1];
    const rest = cards.filter((item) => item.id !== card.id);
    const removal = card.kind === "unsupported" ? { remove_unsupported: [card.id] } : {};
    try {
      const saved = await save.mutateAsync({ version: layout.data.version, cards: rest, ...removal });
      if (saved.cards.some((item) => item.id === card.id)) {
        setConflict({ message: CONFLICT.message });
        afterDialog.current = stayPut;
        return;
      }
    } catch (error) {
      if (!settleWrite(error)) throw error;
      afterDialog.current = stayPut;
      return;
    }
    const users = cardsUsing(card.id, cards);
    for (const user of users) cache.storeValue(user.id, null);
    if (users.length > 0) void values.refetch();
    if (rest.length === 0) {
      setFillFrom(null);
      afterDialog.current = findEmptyHeading;
    } else if (next) afterDialog.current = () => findCardMenu(next.id);
    else afterDialog.current = () => document.getElementById(ADD_CARD_ID);
    notify.success(REMOVE.done);
  };

  const restoreReady = async () => {
    if (!layout.data) return;
    const { version } = layout.data;
    try {
      const { data } = await restore.mutateAsync(version);
      if (data.version === version) {
        notify.info(RESTORE.nothing);
        return;
      }
    } catch (error) {
      if (settleWrite(error)) {
        afterDialog.current = stayPut;
        return;
      }
      if (isHandledByTheShell(error)) return;
      const current = await cache.reloadLayout().catch(() => null);
      if (!current || current.version === version) {
        notify.error(current ? RESTORE.failed : RESTORE.unknown);
        return;
      }
    }
    void values.refetch();
    setIsNoticeClosed(false);
    afterDialog.current = findHeading;
  };

  const prepare = () => {
    if (!layout.data) return;
    restore.reset();
    setIsNoticeClosed(false);
    if (fillFrom === layout.data.version) void ready.refetch();
    else setFillFrom(layout.data.version);
    focusNext(findHeading);
  };

  const emptyState = (): EmptyPanelState => {
    if (!canRead) return "no_permission";
    if (fillFrom === null) return "removed";
    if (ready.isPending || ready.isFetching) return "preparing";
    if (ready.isError) return "failed";
    return ready.data.filled ? "removed" : "no_values";
  };

  const leaveEditing = () => {
    setEditing(null);
    setEditError(null);
    focusNext(() => document.getElementById(EDIT_GRID_ID));
  };

  const saveEdit = async (edited: LayoutInput["cards"], asked: ReadonlyMap<string, CardValue | null>) => {
    if (!editing) return;
    setEditError(null);
    try {
      const removed = editing.cards.filter((card) => !edited.some(({ id }) => id === card.id));
      const unsupported = removed.filter(({ kind }) => kind === "unsupported").map(({ id }) => id);
      const saved = await save.mutateAsync({
        version: editing.version,
        cards: edited,
        ...(unsupported.length > 0 ? { remove_unsupported: unsupported } : {}),
      });
      for (const [cardId, value] of asked) cache.storeValue(cardId, value);
      if ([...asked.values()].includes(null)) void values.refetch();
      leaveEditing();
      if (saved.cards.length === 0) {
        setFillFrom(null);
        focusNext(findEmptyHeading);
      } else if (saved.cards.some((card) => removed.some(({ id }) => id === card.id))) {
        setConflict({ message: CONFLICT.message });
      }
    } catch (error) {
      if (isConflict(error)) setConflict({ message: errorMessage(error), edit: true });
      else if (!settleWrite(error) && !isHandledByTheShell(error)) {
        setEditError({ message: errorMessage(error), canRetry: !(isApiError(error) && error.status === 422) });
      }
    }
  };

  const status = () => {
    if (layout.data && !hasCards && isOpen) {
      const state = emptyState();
      if (state === "preparing") return READY.pending;
      if (state === "no_values") return READY.noValues.title;
    }
    if (!hasCards || values.isFetching || !evaluatedAt) return "";
    return PANEL.updatedStatus(formatTime(evaluatedAt));
  };

  const valuesFailed = values.isError && !values.isFetching && !(keepsOld && values.data);

  const body = () => {
    if (!layout.data || !(hasCards || isOpen)) {
      return layout.isError ? (
        <ErrorAlert message={LAYOUT_FAILED} onRetry={() => void layout.refetch()} />
      ) : (
        <DashboardGridSkeleton />
      );
    }
    if (editing) {
      return (
        <EditGrid
          cards={editing.cards}
          values={shownValues}
          readOf={charts.readOf}
          onDraftChange={setDrafted}
          catalog={catalog.data}
          fetching={values.isFetching}
          failed={valuesFailed}
          saving={save.isPending}
          refills={canRead}
          error={editError}
          onSave={(edited, asked) => void saveEdit(edited, asked)}
          onLeave={leaveEditing}
        />
      );
    }
    if (!hasCards) {
      return <EmptyPanel state={emptyState()} onPrepare={prepare} />;
    }
    return (
      <>
        <DashboardToolbar
          count={cards.length}
          evaluatedAt={evaluatedAt}
          refreshing={refreshing}
          onRefresh={() => void refresh()}
          onEdit={() => {
            setDrafted(null);
            setEditValues(undefined);
            setEditing(layout.data);
            focusNext(findHeading);
          }}
          onRestore={canRead ? () => setRestoring(true) : undefined}
        />
        {valuesFailed && isBusy(values.error) ? (
          <Alert variant="warning" role="status">
            <TriangleAlert aria-hidden="true" />
            <AlertDescription className="flex flex-col items-start gap-3">
              <p>{BUSY}</p>
              <Button
                type="button"
                variant="outline"
                className="text-foreground"
                onClick={() => void values.refetch()}
              >
                {RETRY}
              </Button>
            </AlertDescription>
          </Alert>
        ) : valuesFailed ? (
          <ErrorAlert message={PANEL.valuesFailed} onRetry={() => void values.refetch()} />
        ) : null}
        <DashboardGrid
          placed={seen}
          values={values.data}
          catalog={catalog.data}
          fetching={values.isFetching}
          failed={valuesFailed}
          chartOf={charts.readOf}
          onGone={reloadGone}
          onRemove={(card) => setRemoving({ card, cards, open: true })}
        />
      </>
    );
  };

  return (
    <section
      ref={section}
      aria-labelledby={HEADING_ID}
      className="flex flex-col gap-4 rounded-xl has-[>h2:focus-visible]:ring-2 has-[>h2:focus-visible]:ring-ring"
    >
      <h2
        id={HEADING_ID}
        tabIndex={-1}
        className="sr-only"
      >
        {PANEL.title}
      </h2>
      <p role="status" className="sr-only">
        {status()}
      </p>
      {(restore.data?.meta ?? ready.data)?.truncated && !isNoticeClosed && hasCards ? (
        <Alert variant="info" role="status">
          <Info aria-hidden="true" />
          <AlertDescription className="flex flex-col items-start gap-3 sm:flex-row sm:items-center sm:justify-between">
            <p>{READY.truncated}</p>
            <Button
              type="button"
              variant="ghost"
              size="sm"
              className="text-foreground max-md:h-11"
              onClick={() => {
                setIsNoticeClosed(true);
                focusNext(findHeading);
              }}
            >
              {READY.dismiss}
            </Button>
          </AlertDescription>
        </Alert>
      ) : null}
      {body()}
      {removing ? (
        <RemoveCardDialog
          open={removing.open}
          onOpenChange={(open) => setRemoving((current) => (current ? { ...current, open } : null))}
          card={removing.card}
          cards={removing.cards}
          description={canRead && removing.cards.length === 1 ? REMOVE.lastDescription() : undefined}
          onConfirm={() => removeCard(removing.card)}
          onCloseAutoFocus={focusAfterDialog}
        />
      ) : null}
      <ConfirmDialog
        open={restoring}
        onOpenChange={setRestoring}
        title={RESTORE.title}
        description={RESTORE.description}
        confirmLabel={PANEL.restore}
        pendingLabel={READY.pending}
        onConfirm={restoreReady}
        onCloseAutoFocus={focusAfterDialog}
      />
      <ConflictDialog
        message={conflict?.message ?? null}
        onReload={async () => {
          await reload();
          setEditing(null);
          setEditError(null);
          setConflict(null);
        }}
        onBack={
          conflict?.edit
            ? () => {
                goesBackToEdit.current = true;
                setConflict(null);
              }
            : undefined
        }
        onClosed={() => {
          focusElement(goesBackToEdit.current ? document.getElementById(SAVE_EDIT_ID) : findHeading());
          goesBackToEdit.current = false;
        }}
      />
    </section>
  );
}
