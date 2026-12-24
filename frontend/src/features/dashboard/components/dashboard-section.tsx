"use client";

import { Info, TriangleAlert } from "lucide-react";
import { useEffect, useRef, useState } from "react";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { ErrorAlert } from "@/components/shared/error-state";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { isForbidden } from "@/lib/account/refresh-permissions";
import { errorMessage, isApiError, isHandledByTheShell } from "@/lib/api/api-error";
import { formatTime } from "@/lib/formatters";
import { notify } from "@/lib/notify";

import {
  isBusy,
  isConflict,
  isNotEmpty,
  useCatalog,
  useDashboard,
  useDashboardCache,
  useDashboardValues,
  useResetDashboard,
  useSaveDashboard,
  useSuggestCards,
} from "../api/dashboard";
import { useCharts } from "../api/charts";
import type { Dashboard, LayoutCard } from "../api/types";
import { chartNeedsCatalog } from "../lib/chart-text";
import { isChartCard } from "../lib/charts";
import { needsCatalog } from "../lib/filter-words";
import { cardTitleId, takeCardFocus } from "../lib/focus-card";
import { cardName, isKnownCard } from "../lib/known-card";
import { isKnownValue } from "../lib/known-value";
import {
  BUSY,
  CLEAR,
  CONFLICT,
  LAYOUT_FAILED,
  ORGANIZE,
  PANEL,
  REMOVE,
  RETRY,
  SUGGESTIONS,
} from "../lib/texts";
import { cutText } from "../lib/title";
import { focusElement, useNextFocus, type FindTarget } from "../lib/use-next-focus";
import { ConflictDialog } from "./conflict-dialog";
import { DashboardGrid, DashboardGridSkeleton } from "./dashboard-grid";
import { ADD_CARD_ID, DashboardToolbar } from "./dashboard-toolbar";
import { EmptyPanel } from "./empty-panel";
import { OrganizePanel } from "./organize-panel";

const HEADING_ID = "meu-painel";
const DIALOG_TITLE_LIMIT = 40;

type Notice = "truncated" | "none";

function findCardMenu(cardId: string): HTMLElement | null {
  const card = document.getElementById(cardTitleId(cardId))?.closest("section");
  return card?.querySelector<HTMLElement>('button[aria-haspopup="menu"]') ?? null;
}

export function DashboardSection({ onForbidden }: { onForbidden: () => void }) {
  const layout = useDashboard();
  const cache = useDashboardCache();
  const cards = layout.data?.cards ?? [];
  const hasCards = cards.length > 0;
  const hasNumbers = cards.some(isKnownCard);
  const values = useDashboardValues(hasNumbers);
  const charts = useCharts(cards.filter(isChartCard), {
    layoutVersion: layout.data?.version ?? 0,
    numbersRunning: values.isFetching,
    onGone: () => void layout.refetch(),
  });
  const wantsNames = cards.some((card) => {
    if (isChartCard(card)) return chartNeedsCatalog(card);
    const value = values.data?.cards.find((item) => item.id === card.id);
    return isKnownCard(card) && (!value || isKnownValue(value)) && needsCatalog(card, value);
  });
  const catalog = useCatalog(wantsNames);
  const save = useSaveDashboard();
  const reset = useResetDashboard();
  const suggest = useSuggestCards();

  const [organizing, setOrganizing] = useState<Dashboard | null>(null);
  const [orderError, setOrderError] = useState<string | null>(null);
  const [removing, setRemoving] = useState<{ card: LayoutCard; open: boolean } | null>(null);
  const [clearing, setClearing] = useState(false);
  const [refreshingNumbers, setRefreshingNumbers] = useState(false);
  const [refreshingCharts, setRefreshingCharts] = useState(false);
  const [keepsOld, setKeepsOld] = useState(false);
  const [notice, setNotice] = useState<Notice | null>(null);
  const [conflict, setConflict] = useState<{ message: string; order: boolean } | null>(null);

  const section = useRef<HTMLElement>(null);
  const afterDialog = useRef<FindTarget | null>(null);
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
  const newestVersion = Math.max(values.data?.version ?? 0, charts.newestVersion);
  const isBehind = layout.data !== undefined && newestVersion > layout.data.version;
  useEffect(() => {
    if (isBehind) void refetchLayout();
  }, [isBehind, refetchLayout]);

  const reload = async () => {
    const current = await cache.reloadLayout();
    if (current.cards.some(isKnownCard)) void values.refetch();
  };

  if (refreshingCharts && !charts.pending) setRefreshingCharts(false);

  const refresh = async () => {
    charts.refresh();
    setRefreshingCharts(true);
    if (!hasNumbers) return;
    setRefreshingNumbers(true);
    setKeepsOld(true);
    const result = await values.refetch();
    setRefreshingNumbers(false);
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
    const next = rest.at(index);
    if (rest.length === 0) afterDialog.current = findEmptyHeading;
    else if (next) afterDialog.current = () => findCardMenu(next.id);
    else afterDialog.current = () => document.getElementById(ADD_CARD_ID);
    notify.success(REMOVE.done);
  };

  const clearPanel = async () => {
    if (!layout.data) return;
    try {
      await reset.mutateAsync(layout.data.version);
    } catch (error) {
      if (!settleWrite(error)) throw error;
      afterDialog.current = stayPut;
      return;
    }
    setNotice(null);
    afterDialog.current = findEmptyHeading;
    notify.success(CLEAR.done);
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

  const suggestCards = async () => {
    if (!layout.data) return;
    setNotice(null);
    try {
      const { data, meta } = await suggest.mutateAsync(layout.data.version);
      if (data.cards.length === 0) {
        setNotice("none");
        return;
      }
      notify.success(SUGGESTIONS.added(data.cards.length));
      if (meta.truncated) setNotice("truncated");
      focusNext(() => document.getElementById(cardTitleId(data.cards[0].id)));
    } catch (error) {
      if (isNotEmpty(error)) {
        notify.info(SUGGESTIONS.notEmpty);
        await reload().catch(() => notify.error(LAYOUT_FAILED));
        return;
      }
      if (!settleWrite(error) && !isHandledByTheShell(error)) notify.error(SUGGESTIONS.failed);
    }
  };

  const status = () => {
    if (suggest.isPending) return SUGGESTIONS.pending;
    const evaluatedAt = hasNumbers ? values.data?.evaluated_at : charts.oldestAt;
    if (!hasCards || values.isFetching || !evaluatedAt) return "";
    return PANEL.updatedStatus(formatTime(evaluatedAt));
  };

  const valuesFailed = values.isError && !values.isFetching && !(keepsOld && values.data);

  const shownTimes = [hasNumbers ? values.data?.evaluated_at : null, charts.oldestAt].filter(Boolean);
  const oldestShown = shownTimes.sort().at(0) ?? null;

  const body = () => {
    if (!layout.data) {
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
    if (!hasCards) {
      return <EmptyPanel suggesting={suggest.isPending} onSuggest={() => void suggestCards()} />;
    }
    return (
      <>
        <DashboardToolbar
          count={cards.length}
          evaluatedAt={oldestShown}
          refreshing={refreshingNumbers || refreshingCharts}
          onRefresh={() => void refresh()}
          onOrganize={() => {
            setOrganizing(layout.data);
            focusNext(findHeading);
          }}
          onClear={() => setClearing(true)}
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
          cards={cards}
          charts={charts}
          values={values.data}
          catalog={catalog.data}
          naming={catalog.isLoading}
          fetching={values.isFetching}
          failed={valuesFailed}
          onGone={() => void reload().catch(() => notify.error(LAYOUT_FAILED))}
          onRemove={(card) => setRemoving({ card, open: true })}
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
      {notice === "truncated" && hasCards ? (
        <Alert variant="info" role="status">
          <Info aria-hidden="true" />
          <AlertDescription className="flex flex-col items-start gap-3 sm:flex-row sm:items-center sm:justify-between">
            <p>{SUGGESTIONS.truncated}</p>
            <Button
              type="button"
              variant="ghost"
              size="sm"
              className="text-foreground max-md:h-11"
              onClick={() => {
                setNotice(null);
                focusNext(findHeading);
              }}
            >
              {SUGGESTIONS.dismiss}
            </Button>
          </AlertDescription>
        </Alert>
      ) : null}
      {notice === "none" && !hasCards ? (
        <Alert variant="info" role="status">
          <Info aria-hidden="true" />
          <AlertDescription>{SUGGESTIONS.none}</AlertDescription>
        </Alert>
      ) : null}
      {body()}
      <ConfirmDialog
        open={removing?.open ?? false}
        onOpenChange={(open) => setRemoving((current) => (current ? { ...current, open } : null))}
        title={REMOVE.title(cutText(removing ? cardName(removing.card, cards) : "", DIALOG_TITLE_LIMIT))}
        description={REMOVE.description}
        confirmLabel={REMOVE.confirm}
        pendingLabel={REMOVE.pending}
        onConfirm={() => (removing ? removeCard(removing.card) : undefined)}
        onCloseAutoFocus={focusAfterDialog}
      />
      <ConfirmDialog
        open={clearing}
        onOpenChange={setClearing}
        title={CLEAR.title}
        description={CLEAR.description(cards.length)}
        confirmLabel={CLEAR.confirm}
        pendingLabel={CLEAR.pending}
        onConfirm={clearPanel}
        onCloseAutoFocus={focusAfterDialog}
      />
      <ConflictDialog
        message={conflict?.message ?? null}
        orderNotSaved={conflict?.order}
        onReload={async () => {
          await reload();
          setOrganizing(null);
          setOrderError(null);
          setConflict(null);
        }}
        onClosed={() => focusElement(findHeading())}
      />
    </section>
  );
}
