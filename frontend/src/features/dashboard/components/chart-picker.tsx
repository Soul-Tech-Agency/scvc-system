"use client";

import { ChartNoAxesColumn } from "lucide-react";
import { useRouter } from "next/navigation";
import { useRef, useState } from "react";

import { EmptyState } from "@/components/shared/empty-state";
import { Button } from "@/components/ui/button";
import { Spinner } from "@/components/ui/spinner";
import { notify } from "@/lib/notify";
import { cn } from "@/lib/utils";

import { useDashboardCache } from "../api/dashboard";
import type { Catalog, ChartId, Dashboard } from "../api/types";
import { formToChart, newChartForm } from "../lib/chart-form-values";
import { CHART_DEFINITIONS, CHART_IDS } from "../lib/charts";
import { requestCardFocus } from "../lib/focus-card";
import { DASHBOARD_PATH } from "../lib/paths";
import { CHART_NAMES, CHARTS } from "../lib/texts";
import { ConflictDialog } from "./conflict-dialog";
import { SaveAlerts } from "./save-alerts";
import { HandledError, useSaveCard } from "./use-save-card";

const HEADING_ID = "graficos-prontos";
const GROUP_ID = "graficos-de-dinheiro";
const TWO_SERIES: readonly ChartId[] = ["money_in_and_out", "open_by_due_month", "overdue_by_delay"];

const ONE_SERIES = ["h-3 bg-chart-1", "h-5 bg-chart-1", "h-6 bg-chart-1"];
const PAIRS = ["h-4 bg-chart-1", "h-3 border border-chart-2", "h-6 bg-chart-1", "h-4 border border-chart-2"];
const BARS = ["w-6 bg-chart-1", "w-4 bg-chart-1", "w-3 bg-chart-1"];

function Thumbnail({ chart }: { chart: ChartId }) {
  const isBars = CHART_DEFINITIONS[chart].shape === "bars";
  const shapes = isBars ? BARS : TWO_SERIES.includes(chart) ? PAIRS : ONE_SERIES;
  return (
    <span
      aria-hidden="true"
      className={cn(
        "flex size-11 shrink-0 gap-0.5 rounded-lg bg-secondary p-2.5",
        isBars ? "flex-col justify-center" : "items-end",
      )}
    >
      {shapes.map((shape, index) => (
        <span key={index} className={cn("rounded-[2px]", isBars ? "h-1.5" : "flex-1", shape)} />
      ))}
    </span>
  );
}

export function ChartPicker({
  layout,
  catalog,
  onCustomize,
  onForbidden,
}: {
  layout: Dashboard;
  catalog: Catalog;
  onCustomize: (chart: ChartId) => void;
  onForbidden: () => void;
}) {
  const router = useRouter();
  const cache = useDashboardCache();
  const saving = useSaveCard(layout, CHARTS.addFailed, onForbidden);
  const [adding, setAdding] = useState<ChartId | null>(null);
  const heading = useRef<HTMLHeadingElement>(null);
  const offered = CHART_IDS.filter((id) => catalog.charts.some((chart) => chart.id === id));

  const add = async (chart: ChartId) => {
    if (adding) return;
    if (CHART_DEFINITIONS[chart].options.includes("category_id")) {
      onCustomize(chart);
      return;
    }
    const id = crypto.randomUUID();
    setAdding(chart);
    try {
      await saving.saveCard(formToChart(id, chart, newChartForm(chart)));
    } catch (error) {
      if (!(error instanceof HandledError)) notify.error(CHARTS.addFailed);
      setAdding(null);
      return;
    }
    requestCardFocus(id);
    notify.success(CHARTS.added);
    router.push(DASHBOARD_PATH);
  };

  if (offered.length === 0) return <EmptyState icon={ChartNoAxesColumn} title={CHARTS.title} description={CHARTS.none} />;

  return (
    <section aria-labelledby={HEADING_ID} className="flex flex-col gap-4">
      <SaveAlerts refusal={saving.tooHeavy} isFull={saving.isFull} />
      <div className="flex flex-col gap-1">
        <h2
          ref={heading}
          id={HEADING_ID}
          tabIndex={-1}
          className="self-start rounded-sm text-lg font-semibold outline-none focus-visible:ring-2 focus-visible:ring-ring"
        >
          {CHARTS.title}
        </h2>
        <p className="text-sm text-muted-foreground">{CHARTS.help}</p>
      </div>
      <div className="overflow-hidden rounded-xl border bg-card">
        <h3 id={GROUP_ID} className="px-4 pt-3 pb-1.5 text-sm font-medium text-muted-foreground">
          {CHARTS.money}
        </h3>
        <ul aria-labelledby={GROUP_ID} className="grid grid-cols-1 lg:grid-cols-2">
          {offered.map((chart) => (
            <li key={chart} className="flex min-h-17 min-w-0 items-center gap-1 border-t pe-2">
              <button
                type="button"
                aria-disabled={adding !== null || undefined}
                onClick={() => void add(chart)}
                className="flex min-w-0 flex-1 cursor-pointer items-center gap-3.5 self-stretch py-2.5 ps-4 text-start font-medium outline-none hover:bg-accent focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-inset"
              >
                <Thumbnail chart={chart} />
                <span className="min-w-0 wrap-anywhere">{CHART_NAMES[chart]}</span>
                {adding === chart ? <Spinner aria-hidden="true" className="ms-auto" /> : null}
              </button>
              <Button
                type="button"
                variant="ghost"
                className="h-11 shrink-0 px-2 text-primary"
                aria-label={CHARTS.customizeName(CHART_NAMES[chart])}
                disabled={adding !== null}
                onClick={() => onCustomize(chart)}
              >
                {CHARTS.customize}
              </Button>
            </li>
          ))}
        </ul>
      </div>
      <p role="status" className="sr-only">
        {adding ? CHARTS.adding : ""}
      </p>
      <ConflictDialog
        message={saving.conflict}
        onReload={async () => {
          await cache.reloadLayout();
          saving.closeConflict();
        }}
        onClosed={() => heading.current?.focus()}
      />
    </section>
  );
}
