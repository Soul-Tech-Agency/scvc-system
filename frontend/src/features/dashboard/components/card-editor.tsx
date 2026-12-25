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
import { useActiveCompany, useCan } from "@/lib/account/active-company-context";
import { isForbidden } from "@/lib/account/refresh-permissions";

import { useCatalog, useDashboard } from "../api/dashboard";
import type { Catalog, Dashboard } from "../api/types";
import { cardDraft } from "../lib/card-draft";
import { cardToForm, newCardForm } from "../lib/form-values";
import { availableCharts, NEW_CHOICE, withFirstProduct, type ReadableChoices } from "../lib/chart-choice";
import { cardTitle } from "../lib/known-card";
import { isEditableCard } from "../lib/known-chart";
import { DASHBOARD_PATH } from "../lib/paths";
import { BACK_TO_PANEL, CARD, CATALOG_FAILED, EDITOR, LAYOUT_FAILED, NOTHING_TO_READ, PANEL } from "../lib/texts";
import { CardEditorForm, type CardFormStart } from "./card-form";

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
  const readsCategories = useCan("category:read");
  const readsPayrollSummary = useCan("payroll_summary:read");
  const readsPayroll = useCan("payroll:read");
  const categories = readsCategories && (readsPayrollSummary || readsPayroll);
  const readable = useMemo<ReadableChoices>(
    () => ({ accounts, products, harvests, categories }),
    [accounts, products, harvests, categories],
  );
  const userId = active?.userId;
  const companyId = active?.company.id;
  const draft = useMemo(() => cardDraft(userId, companyId, cardId), [userId, companyId, cardId]);
  const [start] = useState<CardFormStart | null>(() => {
    if (cardId === null) {
      const choice = withFirstProduct({ ...NEW_CHOICE, chart: availableCharts(catalog).at(0) ?? null }, catalog);
      const saved = newCardForm(catalog.metrics.length > 0 ? "number" : "chart", choice);
      return { cardId: crypto.randomUUID(), isNew: true, saved, draft: draft.read() };
    }
    const stored = layout.cards.find((card) => card.id === cardId);
    const typed = draft.read();
    if (stored && isEditableCard(stored)) {
      return { cardId, isNew: false, saved: cardToForm(stored), draft: typed };
    }
    return null;
  });
  const current = layout.cards.find((card) => card.id === cardId);
  if (current && !isEditableCard(current)) {
    return <UnsupportedEditor title={cardTitle(current, layout.cards)} wasOpen={start !== null} />;
  }

  if (!start) {
    return (
      <EmptyState
        icon={SearchX}
        title={EDITOR.notFoundTitle}
        description={EDITOR.notFoundDescription}
        action={<BackToPanel />}
      />
    );
  }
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
  const isNew = cardId === null;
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
    const isChart = layout.data.cards.some(({ id, kind }) => id === cardId && kind === "chart");
    const hasCharts = isNew && availableCharts(catalog.data).length > 0;
    if (catalog.data.metrics.length === 0 && !isChart && !hasCharts) {
      return (
        <EmptyState
          icon={Lock}
          title={NOTHING_TO_READ.title}
          description={NOTHING_TO_READ.description}
          action={<BackToPanel />}
        />
      );
    }
    return (
      <OpenedEditor
        cardId={cardId}
        layout={layout.data}
        catalog={catalog.data}
        onForbidden={() => setForbidden(true)}
      />
    );
  };

  return (
    <>
      <PageHeader
        title={title}
        description={isNew ? EDITOR.newDescription : EDITOR.editDescription}
        breadcrumb={
          <PageBreadcrumb trail={[{ label: PANEL.page, href: DASHBOARD_PATH }]} current={title} />
        }
      />
      {body()}
    </>
  );
}
