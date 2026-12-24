"use client";

import { CircleHelp, Lock, SearchX } from "lucide-react";
import Link from "next/link";
import { useEffect, useMemo, useRef, useState } from "react";

import { EmptyState } from "@/components/shared/empty-state";
import { ErrorAlert } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { PageBreadcrumb } from "@/components/shared/page-breadcrumb";
import { PageHeader } from "@/components/shared/page-header";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { useActiveCompany, useCan } from "@/lib/account/active-company-context";
import { isForbidden } from "@/lib/account/refresh-permissions";

import { useCatalog, useDashboard } from "../api/dashboard";
import type { Catalog, ChartId, Dashboard } from "../api/types";
import { cardDraft, chartDraft } from "../lib/card-draft";
import { newChartForm, readyToForm } from "../lib/chart-form-values";
import { isChartCard } from "../lib/charts";
import { cardToForm, newCardForm } from "../lib/form-values";
import { cardTitle, isKnownCard } from "../lib/known-card";
import { DASHBOARD_PATH } from "../lib/paths";
import {
  BACK_TO_PANEL,
  CARD,
  CATALOG_FAILED,
  CHARTS,
  EDITOR,
  KIND_OF_CARD,
  LAYOUT_FAILED,
  NOTHING_TO_READ,
  PANEL,
} from "../lib/texts";
import type { Readable } from "../lib/validation";
import { CardEditorForm, type CardFormStart } from "./card-form";
import { ChartEditorForm, type ChartFormStart } from "./chart-form";
import { ChartPicker } from "./chart-picker";

function BackToPanel() {
  return (
    <Button asChild>
      <Link href={DASHBOARD_PATH}>{BACK_TO_PANEL}</Link>
    </Button>
  );
}

function EditorSkeleton() {
  return (
    <div role="status" aria-label={EDITOR.loading} className="flex max-w-2xl flex-col gap-8">
      {["h-10", "h-32", "h-16", "h-10"].map((height, index) => (
        <div key={index} className="flex flex-col gap-2">
          <Skeleton className="h-4 w-24 motion-reduce:animate-none" />
          <Skeleton className={`w-full motion-reduce:animate-none ${height}`} />
        </div>
      ))}
    </div>
  );
}

function UnsupportedEditor({ title, wasOpen }: { title: string; wasOpen: boolean }) {
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!wasOpen) return;
    const heading = box.current?.querySelector<HTMLElement>("h2");
    heading?.setAttribute("tabindex", "-1");
    heading?.focus();
  }, [wasOpen]);
  return (
    <div ref={box}>
      <EmptyState icon={CircleHelp} title={title} description={CARD.unsupported} action={<BackToPanel />} />
    </div>
  );
}

function NothingToRead() {
  return (
    <EmptyState
      icon={Lock}
      title={NOTHING_TO_READ.title}
      description={NOTHING_TO_READ.description}
      action={<BackToPanel />}
    />
  );
}

function CardNotFound() {
  return (
    <EmptyState
      icon={SearchX}
      title={EDITOR.notFoundTitle}
      description={EDITOR.notFoundDescription}
      action={<BackToPanel />}
    />
  );
}

function OpenedChart({
  cardId,
  newChart = null,
  layout,
  catalog,
  onForbidden,
}: {
  cardId: string | null;
  newChart?: ChartId | null;
  layout: Dashboard;
  catalog: Catalog;
  onForbidden: () => void;
}) {
  const active = useActiveCompany();
  const userId = active?.userId;
  const companyId = active?.company.id;
  const [opened] = useState(() => {
    const stored = layout.cards.find((card) => card.id === cardId);
    const card = stored && isChartCard(stored) ? stored : null;
    const chart = card?.ready.chart ?? newChart;
    if (!chart) return null;
    const draft = chartDraft(userId, companyId, cardId, chart);
    const start: ChartFormStart = {
      cardId: cardId ?? crypto.randomUUID(),
      isNew: card === null,
      chart,
      saved: card ? readyToForm(card.title, card.width, card.ready) : newChartForm(chart),
      draft: draft.read(),
    };
    return { start, draft };
  });
  if (!opened) return <CardNotFound />;
  return (
    <ChartEditorForm
      start={opened.start}
      draft={opened.draft}
      layout={layout}
      catalog={catalog}
      onForbidden={onForbidden}
    />
  );
}

type NewCardKind = "number" | "chart";

function NewCard({
  layout,
  catalog,
  kind,
  onKindChange,
  onCustomize,
  onForbidden,
}: {
  layout: Dashboard;
  catalog: Catalog;
  kind: NewCardKind;
  onKindChange: (kind: NewCardKind) => void;
  onCustomize: (chart: ChartId) => void;
  onForbidden: () => void;
}) {
  return (
    <Tabs value={kind} onValueChange={(next) => onKindChange(next as NewCardKind)} className="gap-6">
      <TabsList aria-label={KIND_OF_CARD.label} className="w-full max-md:h-12! md:w-90">
        <TabsTrigger value="number">{KIND_OF_CARD.number}</TabsTrigger>
        <TabsTrigger value="chart">{KIND_OF_CARD.chart}</TabsTrigger>
      </TabsList>
      <TabsContent value="number" forceMount className="data-[state=inactive]:hidden">
        {catalog.metrics.length === 0 ? (
          <NothingToRead />
        ) : (
          <OpenedEditor cardId={null} layout={layout} catalog={catalog} onForbidden={onForbidden} />
        )}
      </TabsContent>
      <TabsContent value="chart">
        <ChartPicker layout={layout} catalog={catalog} onCustomize={onCustomize} onForbidden={onForbidden} />
      </TabsContent>
    </Tabs>
  );
}

function OpenedEditor({
  cardId,
  layout,
  catalog,
  onForbidden,
}: {
  cardId: string | null;
  layout: Dashboard;
  catalog: Catalog;
  onForbidden: () => void;
}) {
  const active = useActiveCompany();
  const accounts = useCan("account:read");
  const products = useCan("product:read");
  const harvests = useCan("harvest:read");
  const readable = useMemo<Readable>(
    () => ({ accounts, products, harvests }),
    [accounts, products, harvests],
  );
  const userId = active?.userId;
  const companyId = active?.company.id;
  const draft = useMemo(() => cardDraft(userId, companyId, cardId), [userId, companyId, cardId]);
  const [start] = useState<CardFormStart | null>(() => {
    if (cardId === null) {
      return { cardId: crypto.randomUUID(), isNew: true, saved: newCardForm(), draft: draft.read() };
    }
    const stored = layout.cards.find((card) => card.id === cardId);
    const typed = draft.read();
    if (stored && isKnownCard(stored)) {
      return { cardId, isNew: false, saved: cardToForm(stored), draft: typed };
    }
    return null;
  });
  const current = layout.cards.find((card) => card.id === cardId);
  if (current && !isKnownCard(current)) {
    return <UnsupportedEditor title={cardTitle(current, layout.cards)} wasOpen={start !== null} />;
  }

  if (!start) return <CardNotFound />;
  return (
    <CardEditorForm
      start={start}
      draft={draft}
      layout={layout}
      catalog={catalog}
      readable={readable}
      onForbidden={onForbidden}
    />
  );
}

export function CardEditor({ cardId = null }: { cardId?: string | null }) {
  const companyId = useActiveCompany()?.company.id;
  return <CompanyCardEditor key={companyId} cardId={cardId} />;
}

function CompanyCardEditor({ cardId }: { cardId: string | null }) {
  const layout = useDashboard();
  const catalog = useCatalog();
  const [forbidden, setForbidden] = useState(false);
  const [opened, setOpened] = useState(false);
  const isRead = layout.isSuccess && layout.isFetchedAfterMount;
  if (isRead && !opened) setOpened(true);
  const [chosenKind, setChosenKind] = useState<NewCardKind | null>(null);
  const [customizing, setCustomizing] = useState<ChartId | null>(null);
  const [isChart, setIsChart] = useState<boolean | null>(null);
  const stored = layout.data?.cards.find((card) => card.id === cardId);
  if (isRead && isChart === null) setIsChart(stored !== undefined && isChartCard(stored));
  const isNew = cardId === null;
  const kind = chosenKind ?? (catalog.data?.metrics.length === 0 ? "chart" : "number");
  const isPicking = isNew && customizing === null && kind === "chart";
  const title = isNew ? EDITOR.newTitle : EDITOR.editTitle;

  if (forbidden || isForbidden(layout.error) || isForbidden(catalog.error)) return <ForbiddenState />;

  const body = () => {
    if (catalog.isError && !catalog.data) {
      return <ErrorAlert message={CATALOG_FAILED} onRetry={() => void catalog.refetch()} />;
    }
    if (layout.isError && !layout.isFetching && !opened) {
      return <ErrorAlert message={LAYOUT_FAILED} onRetry={() => void layout.refetch()} />;
    }
    if (!catalog.data || !layout.data || !(opened || isRead)) return <EditorSkeleton />;
    const { metrics, charts } = catalog.data;
    const shared = { layout: layout.data, catalog: catalog.data, onForbidden: () => setForbidden(true) };
    if (metrics.length === 0 && charts.length === 0) return <NothingToRead />;
    if (customizing) return <OpenedChart cardId={null} newChart={customizing} {...shared} />;
    if (isNew) {
      return <NewCard kind={kind} onKindChange={setChosenKind} onCustomize={setCustomizing} {...shared} />;
    }
    const isUnknown = stored !== undefined && !isKnownCard(stored) && !isChartCard(stored);
    if (isChart && !isUnknown) return <OpenedChart cardId={cardId} {...shared} />;
    return metrics.length === 0 ? <NothingToRead /> : <OpenedEditor cardId={cardId} {...shared} />;
  };

  return (
    <>
      <PageHeader
        title={title}
        description={isPicking ? CHARTS.description : isNew ? EDITOR.newDescription : EDITOR.editDescription}
        breadcrumb={
          <PageBreadcrumb trail={[{ label: PANEL.page, href: DASHBOARD_PATH }]} current={title} />
        }
      />
      {body()}
    </>
  );
}
