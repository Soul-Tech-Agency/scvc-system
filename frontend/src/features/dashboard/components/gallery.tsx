"use client";

import { GripVertical, X } from "lucide-react";
import Link from "next/link";
import { useId, useState } from "react";

import { ErrorAlert } from "@/components/shared/error-state";
import { SearchInput } from "@/components/shared/search-input";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";

import type { ChartId } from "../api/chart-types";
import type { Catalog } from "../api/types";
import { galleryGroups, searchGallery, type GalleryItem } from "../lib/gallery";
import { FORMULA_BAR } from "../lib/formula-text/texts";
import { NEW_CARD_PATH } from "../lib/paths";
import { CATALOG_FAILED, EDIT_GRID, EDITOR, FULL_PANEL, NOTHING_TO_READ } from "../lib/texts";
import { useNextFocus } from "../lib/use-next-focus";
import { KindDrawing } from "./chart-drawing";
import { ChartPreviewPanel } from "./chart-preview-panel";

export function Gallery({
  catalog,
  failed,
  isFull,
  disabled,
  onRetry,
  onAdd,
  onClose,
}: {
  catalog: Catalog | undefined;
  failed: boolean;
  isFull: boolean;
  disabled: boolean;
  onRetry: () => void;
  onAdd: (card: GalleryItem["card"]) => void;
  onClose: () => void;
}) {
  const [query, setQuery] = useState("");
  const [previewed, setPreviewed] = useState<ChartId | null>(null);
  const focusNext = useNextFocus();
  const ownId = useId();
  const previewId = `${ownId}-preview`;
  const fullId = `${ownId}-full`;
  const offered = catalog ? galleryGroups(catalog) : [];
  const groups = searchGallery(offered, query);
  const count = groups.reduce((total, { items }) => total + items.length, 0);

  const openPreview = (chart: ChartId) => {
    setPreviewed(chart);
    focusNext(() => {
      const title = document.getElementById(previewId);
      const panel = title?.closest("aside");
      if (panel) panel.scrollTop = 0;
      return title;
    });
  };

  const closePreview = (chart: ChartId) => {
    setPreviewed(null);
    focusNext(() => document.querySelector<HTMLElement>(`[data-gallery-item="${chart}"]`));
  };

  if (previewed && catalog) {
    return (
      <ChartPreviewPanel
        chart={previewed}
        titleId={previewId}
        catalog={catalog}
        isFull={isFull}
        disabled={disabled}
        onAdd={(card) => {
          closePreview(previewed);
          onAdd(card);
        }}
        onBack={() => closePreview(previewed)}
      />
    );
  }

  const list = () => {
    if (!catalog) {
      if (failed) return <ErrorAlert message={CATALOG_FAILED} onRetry={onRetry} />;
      return (
        <div role="status" aria-label={EDITOR.loading} className="flex flex-col gap-2">
          {[1, 2, 3].map((line) => (
            <Skeleton key={line} className="h-11 w-full motion-reduce:animate-none" />
          ))}
        </div>
      );
    }
    if (offered.length === 0) return <p className="text-sm">{NOTHING_TO_READ.title}</p>;
    if (count === 0) return <p className="text-sm">{EDIT_GRID.noneFound}</p>;
    return groups.map(({ id, label, items }) => (
      <div key={id} role="group" aria-labelledby={label ? `${ownId}-${id}` : undefined} className="flex flex-col gap-2">
        {label ? (
          <h4 id={`${ownId}-${id}`} className="text-sm text-muted-foreground">
            {label}
          </h4>
        ) : null}
        <ul className="flex flex-col gap-1">
          {items.map((item) => (
            <li key={item.id}>
              <button
                type="button"
                data-gallery-item={item.id}
                disabled={disabled}
                aria-disabled={isFull || undefined}
                aria-describedby={isFull ? fullId : undefined}
                onClick={() => {
                  if (isFull) return;
                  if (item.chart) openPreview(item.chart);
                  else onAdd(item.card);
                }}
                className="relative flex min-h-9 w-full items-center gap-2 rounded-md border bg-card px-2 py-1.5 text-left text-sm select-none hover:bg-muted focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none aria-disabled:cursor-not-allowed aria-disabled:opacity-50 max-md:min-h-11 lg:not-aria-disabled:cursor-grab"
              >
                <span data-card-handle="" className="touch-none max-lg:hidden">
                  <GripVertical aria-hidden="true" className="size-4 text-muted-foreground" />
                </span>
                <span className="min-w-0 flex-1 wrap-anywhere">{item.label}</span>{" "}
                {item.chart ? <KindDrawing chart={item.chart} /> : null}
                <span className={item.chart ? "sr-only" : "text-muted-foreground"}>{item.detail}</span>
              </button>
            </li>
          ))}
        </ul>
      </div>
    ));
  };

  return (
    <>
      <div className="flex items-center justify-between gap-2">
        <h3 className="font-medium">{EDIT_GRID.add}</h3>
        <Button
          type="button"
          variant="ghost"
          size="icon-sm"
          className="max-md:size-11"
          aria-label={EDIT_GRID.close}
          onClick={onClose}
        >
          <X aria-hidden="true" />
        </Button>
      </div>
      <SearchInput
        value={query}
        onSearch={setQuery}
        label={EDIT_GRID.search}
        placeholder={EDIT_GRID.search}
        className="md:w-full xl:w-full"
      />
      {isFull ? <p id={fullId} className="text-sm text-muted-foreground">{FULL_PANEL}</p> : null}
      {isFull || !catalog?.metrics.length ? null : (
        <Button asChild variant="outline" className="shrink-0">
          <Link href={NEW_CARD_PATH}>{FORMULA_BAR.label}</Link>
        </Button>
      )}
      {list()}
      <p role="status" className="sr-only">
        {query && catalog ? FORMULA_BAR.optionCount(count) : ""}
      </p>
    </>
  );
}
