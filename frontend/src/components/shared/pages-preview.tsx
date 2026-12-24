"use client";

import { Info, Maximize2, RefreshCw, TriangleAlert } from "lucide-react";
import { ToggleGroup } from "radix-ui";
import { useEffect, useId, useState, type ReactNode } from "react";

import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Skeleton } from "@/components/ui/skeleton";
import { Spinner } from "@/components/ui/spinner";
import { useMediaQuery } from "@/lib/use-media-query";
import { cn } from "@/lib/utils";

export const PAGES_PREVIEW_TEXTS = {
  title: "Prévia",
  loading: "Montando a prévia…",
  updating: "Atualizando a prévia…",
  refresh: "Atualizar a prévia",
  zoomGroup: "Zoom da página",
  zoomFit: "Ajustar",
  zoomFitName: "Zoom da página: ajustar à largura",
  zoom100Name: "Zoom da página: 100%",
  zoom150Name: "Zoom da página: 150%",
  enlarge: "Ampliar",
  enlargeName: "Ampliar a página",
  tooLongShort: "O documento passa de 10 páginas.",
};

export function pagesText(count: number): string {
  return count === 1 ? "1 página" : `${count} páginas`;
}

export function pageCountStatus(count: number): string {
  return count === 1 ? "O documento tem 1 página." : `O documento tem ${count} páginas.`;
}

export function pageCaption(page: number, total: number): string {
  return `Página ${page} de ${total}`;
}

export type PreviewStatus = "loading" | "ready" | "updating" | "stale" | "error";
export type PreviewNotice = { text: string; role: "status" | "alert" } | null;
type Zoom = "fit" | "100" | "150";

export type PagesPreviewProps = {
  pages: readonly string[] | null;
  pageCount: number | null;
  tooLong: boolean;
  tooLongMessage: string;
  tooLongId?: string;
  status: PreviewStatus;
  notice?: PreviewNotice;
  onRefresh?: () => void;
  altFor: (page: number, total: number) => string;
  before?: ReactNode;
  className?: string;
};

function useBlobUrls(pages: readonly string[] | null): string[] {
  const [urls, setUrls] = useState<string[]>([]);
  useEffect(() => {
    const created = (pages ?? []).map((svg) => URL.createObjectURL(new Blob([svg], { type: "image/svg+xml" })));
    queueMicrotask(() => setUrls(created));
    return () => created.forEach((url) => URL.revokeObjectURL(url));
  }, [pages]);
  return urls;
}

const ZOOM_WIDTH: Record<Zoom, string> = { fit: "w-full", "100": "w-[210mm]", "150": "w-[315mm]" };

function PaperBox({ zoom, children, className }: { zoom: Zoom; children: ReactNode; className?: string }) {
  return (
    <div className={cn("relative aspect-[210/297] shrink-0 border bg-paper text-paper-foreground", ZOOM_WIDTH[zoom], className)}>{children}</div>
  );
}

export function PagesPreview({
  pages,
  pageCount,
  tooLong,
  tooLongMessage,
  tooLongId,
  status,
  notice = null,
  onRefresh,
  altFor,
  before,
  className,
}: PagesPreviewProps) {
  const phone = useMediaQuery("(max-width: 767px)");
  const [chosenZoom, setZoom] = useState<Zoom | null>(null);
  const zoom: Zoom = chosenZoom ?? (phone ? "100" : "fit");
  const [enlarged, setEnlarged] = useState<number | null>(null);
  const urls = useBlobUrls(pages);
  const total = pageCount ?? urls.length;
  const [announced, setAnnounced] = useState<string>("");
  const [lastCount, setLastCount] = useState<number | null>(null);
  const generatedId = useId();
  const alertId = tooLongId ?? `${generatedId}-too-long`;

  if (status === "ready" && pageCount !== null && pageCount !== lastCount) {
    setLastCount(pageCount);
    if (lastCount !== null) setAnnounced(pageCountStatus(pageCount));
  }

  const busy = status === "updating" || status === "stale";
  const showRefresh = onRefresh && (status === "error" || notice !== null);

  return (
    <div className={cn("flex min-w-0 flex-col gap-3", className)} aria-busy={busy ? "true" : undefined}>
      <div className="flex flex-wrap items-center justify-between gap-2">
        <ToggleGroup.Root
          type="single"
          value={zoom}
          onValueChange={(value) => value && setZoom(value as Zoom)}
          aria-label={PAGES_PREVIEW_TEXTS.zoomGroup}
          className="inline-flex rounded-md border"
        >
          {(
            [
              ["fit", PAGES_PREVIEW_TEXTS.zoomFit, PAGES_PREVIEW_TEXTS.zoomFitName],
              ["100", "100%", PAGES_PREVIEW_TEXTS.zoom100Name],
              ["150", "150%", PAGES_PREVIEW_TEXTS.zoom150Name],
            ] as const
          ).map(([value, label, name]) => (
            <ToggleGroup.Item
              key={value}
              value={value}
              aria-label={name}
              className="h-8 px-3 text-sm focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring data-[state=on]:bg-accent data-[state=on]:text-accent-foreground max-md:h-11"
            >
              {label}
            </ToggleGroup.Item>
          ))}
        </ToggleGroup.Root>
        {showRefresh ? (
          <Button type="button" variant="ghost" size="sm" onClick={onRefresh} className="max-md:h-11">
            <RefreshCw aria-hidden="true" data-icon="inline-start" />
            {PAGES_PREVIEW_TEXTS.refresh}
          </Button>
        ) : null}
      </div>
      {notice ? (
        <p role={notice.role} className="flex items-start gap-2 text-sm">
          {notice.role === "alert" ? (
            <TriangleAlert aria-hidden="true" className="mt-0.5 size-4 shrink-0 text-destructive" />
          ) : (
            <Info aria-hidden="true" className="mt-0.5 size-4 shrink-0" />
          )}
          {notice.text}
        </p>
      ) : null}
      {status === "updating" ? (
        <p className="flex items-center gap-2 text-sm text-muted-foreground">
          <Spinner aria-hidden="true" />
          {PAGES_PREVIEW_TEXTS.updating}
        </p>
      ) : null}
      {before}
      {tooLong ? (
        <Alert variant="warning" id={alertId} role="status" tabIndex={-1}>
          <TriangleAlert aria-hidden="true" />
          <AlertDescription>{tooLongMessage}</AlertDescription>
        </Alert>
      ) : null}
      <p className="sr-only" role="status">
        {announced}
      </p>
      {status === "loading" && urls.length === 0 ? (
        <div className="flex flex-col gap-2">
          <p className="flex items-center gap-2 text-sm text-muted-foreground">
            <Spinner aria-hidden="true" />
            {PAGES_PREVIEW_TEXTS.loading}
          </p>
          <Skeleton className="aspect-[210/297] w-full max-w-[210mm]" />
        </div>
      ) : (
        <>
          {pageCount !== null && urls.length > 0 ? <p className="text-sm text-muted-foreground">{pagesText(pageCount)}</p> : null}
          <div className={cn("flex flex-col gap-4 overflow-auto bg-muted p-3", zoom !== "fit" && "items-start")}>
            {urls.map((url, index) => (
              <figure key={url} className="flex flex-col gap-1">
                <figcaption className="flex items-center justify-between gap-2 text-sm text-muted-foreground">
                  {pageCaption(index + 1, total)}
                  {phone ? (
                    <Button type="button" variant="ghost" size="sm" className="h-11" aria-label={PAGES_PREVIEW_TEXTS.enlargeName} onClick={() => setEnlarged(index)}>
                      <Maximize2 aria-hidden="true" data-icon="inline-start" />
                      {PAGES_PREVIEW_TEXTS.enlarge}
                    </Button>
                  ) : null}
                </figcaption>
                <PaperBox zoom={zoom} className={cn(busy && "opacity-60", status === "error" && "opacity-60")}>
                  <img src={url} alt={altFor(index + 1, total)} loading={index === 0 ? "eager" : "lazy"} className="size-full" />
                </PaperBox>
              </figure>
            ))}
            {tooLong ? (
              <PaperBox zoom={zoom} className="flex items-center justify-center border-2 border-dashed bg-paper p-6 text-center">
                <p className="text-sm">{PAGES_PREVIEW_TEXTS.tooLongShort}</p>
              </PaperBox>
            ) : null}
          </div>
        </>
      )}
      <Dialog open={enlarged !== null} onOpenChange={(open) => !open && setEnlarged(null)}>
        <DialogContent className="h-dvh max-w-none overflow-auto sm:max-w-none">
          <DialogHeader>
            <DialogTitle>{enlarged !== null ? pageCaption(enlarged + 1, total) : ""}</DialogTitle>
            <DialogDescription className="sr-only">{PAGES_PREVIEW_TEXTS.title}</DialogDescription>
          </DialogHeader>
          {enlarged !== null && urls[enlarged] ? (
            <div className="w-[210mm] border bg-paper text-paper-foreground">
              <img src={urls[enlarged]} alt={altFor(enlarged + 1, total)} className="w-full" />
            </div>
          ) : null}
        </DialogContent>
      </Dialog>
    </div>
  );
}
