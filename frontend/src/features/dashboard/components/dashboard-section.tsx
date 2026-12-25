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
import type { CardValue, Dashboard, LayoutCard } from "../api/types";
import { needsCatalog } from "../lib/filter-words";
import { cardTitleId, takeCardFocus } from "../lib/focus-card";
import { cardsInPlace } from "../lib/grid/placed-cards";
import { isKnownCard } from "../lib/known-card";
import { isKnownValue } from "../lib/known-value";
import { cardsUsing } from "../lib/references";
import {
  BUSY,
  CONFLICT,
  LAYOUT_FAILED,
  ORGANIZE,
  PANEL,
  READY,
  REMOVE,
  RESTORE,
  RETRY,
} from "../lib/texts";
import { focusElement, useNextFocus, type FindTarget } from "../lib/use-next-focus";
import { ConflictDialog } from "./conflict-dialog";
import { DashboardGrid, DashboardGridSkeleton } from "./dashboard-grid";
import { ADD_CARD_ID, DashboardToolbar, EDIT_GRID_ID } from "./dashboard-toolbar";
import { EditGrid, SAVE_EDIT_ID } from "./edit-grid";
import { EmptyPanel, type EmptyPanelState } from "./empty-panel";
import { OrganizePanel } from "./organize-panel";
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
  const hasCards = cards.length > 0;
  const values = useDashboardValues(hasCards);
  const wantsNames = cards.some((card) => {
    const value = values.data?.cards.find((item) => item.id === card.id);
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

  const [organizing, setOrganizing] = useState<Dashboard | null>(null);
  const [orderError, setOrderError] = useState<string | null>(null);
  const [editing, setEditing] = useState<Dashboard | null>(null);
  const [editError, setEditError] = useState<{ message: string; canRetry: boolean } | null>(null);
  const [removing, setRemoving] = useState<{ card: LayoutCard; cards: readonly LayoutCard[]; open: boolean } | null>(null);
  const [restoring, setRestoring] = useState(false);
  const [refreshing, setRefreshing] = useState(false);
  const [keepsOld, setKeepsOld] = useState(false);
  const [isNoticeClosed, setIsNoticeClosed] = useState(false);
  const [conflict, setConflict] = useState<{ message: string; order: boolean; edit?: boolean } | null>(null);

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

  const { refetch: refetchLayout } = layout;
  const isBehind =
    values.data !== undefined && layout.data !== undefined && values.data.version > layout.data.version;
  useEffect(() => {
    if (isBehind) void refetchLayout();
  }, [isBehind, refetchLayout]);

  const reload = async () => {
    const current = await cache.reloadLayout();
    if (current.cards.length > 0) void values.refetch();
    else setFillFrom(null);
  };

  const refresh = async () => {
    setRefreshing(true);
    setKeepsOld(true);
    const result = await values.refetch();
    setRefreshing(false);
    if (result.isError && !isHandledByTheShell(result.error)) notify.error(PANEL.refreshFailed);
  };

  const settleWrite = (error: unknown, order = false): boolean => {
    if (isConflict(error)) {
      setConflict({ message: errorMessage(error), order });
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
    const index = cards.findIndex((item) => item.id === card.id);
    const rest = cards.filter((item) => item.id !== card.id);
    const removal = card.kind === "unsupported" ? { remove_unsupported: [card.id] } : {};
    try {
      const saved = await save.mutateAsync({ version: layout.data.version, cards: rest, ...removal });
      if (saved.cards.some((item) => item.id === card.id)) {
        setConflict({ message: CONFLICT.message, order: false });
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
    const next = rest.at(index);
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

  const leaveOrganizing = () => {
    setOrganizing(null);
    setOrderError(null);
    afterDialog.current = null;
    focusNext(findMenu);
  };

  const saveOrder = async (ordered: LayoutCard[]) => {
    if (!organizing) return;
    setOrderError(null);
    try {
      await save.mutateAsync({ version: organizing.version, cards: ordered });
      notify.success(ORGANIZE.done);
      leaveOrganizing();
    } catch (error) {
      if (settleWrite(error, true) || isHandledByTheShell(error)) return;
      if (isApiError(error) && error.status === 422) setOrderError(error.message);
      else notify.error(errorMessage(error));
    }
  };

  const leaveEditing = () => {
    setEditing(null);
    setEditError(null);
    focusNext(() => document.getElementById(EDIT_GRID_ID));
  };

  const saveEdit = async (edited: LayoutCard[], asked: ReadonlyMap<string, CardValue | null>) => {
    if (!editing) return;
    setEditError(null);
    try {
      await save.mutateAsync({ version: editing.version, cards: edited });
      for (const [cardId, value] of asked) cache.storeValue(cardId, value);
      if ([...asked.values()].includes(null)) void values.refetch();
      leaveEditing();
    } catch (error) {
      if (isConflict(error)) setConflict({ message: errorMessage(error), order: false, edit: true });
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
    if (!hasCards || values.isFetching || !values.data) return "";
    return PANEL.updatedStatus(formatTime(values.data.evaluated_at));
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
    if (organizing) {
      return (
        <OrganizePanel
          cards={organizing.cards}
          saving={save.isPending}
          error={orderError}
          onSave={(ordered) => void saveOrder(ordered)}
          onLeave={leaveOrganizing}
        />
      );
    }
    if (editing) {
      return (
        <EditGrid
          cards={editing.cards}
          values={values.data}
          catalog={catalog.data}
          fetching={values.isFetching}
          failed={valuesFailed}
          saving={save.isPending}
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
          evaluatedAt={values.data?.evaluated_at ?? null}
          refreshing={refreshing}
          onRefresh={() => void refresh()}
          onEdit={() => {
            setEditing(layout.data);
            focusNext(findHeading);
          }}
          onOrganize={
            cards.some((card) => card.grid)
              ? undefined
              : () => {
                  setOrganizing(layout.data);
                  focusNext(findHeading);
                }
          }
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
          placed={placed}
          values={values.data}
          catalog={catalog.data}
          fetching={values.isFetching}
          failed={valuesFailed}
          onGone={() => void reload().catch(() => notify.error(LAYOUT_FAILED))}
          onRemove={(card) => setRemoving({ card, cards, open: true })}
        />
      </>
    );
  };

  return (
    <section ref={section} aria-labelledby={HEADING_ID} className="flex flex-col gap-4">
      <h2
        id={HEADING_ID}
        tabIndex={-1}
        className="self-start rounded-sm text-lg font-semibold outline-none focus-visible:ring-2 focus-visible:ring-ring"
      >
        {organizing ? PANEL.organizing : PANEL.title}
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
          description={canRead && removing.cards.length === 1 ? REMOVE.lastDescription : undefined}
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
        orderNotSaved={conflict?.order}
        onReload={async () => {
          await reload();
          setOrganizing(null);
          setOrderError(null);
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
