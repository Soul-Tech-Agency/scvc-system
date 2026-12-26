"use client";

import { useQuery } from "@tanstack/react-query";
import { ArrowLeft, ArrowRight, ImageOff } from "lucide-react";
import { useEffect, useState } from "react";

import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { Spinner } from "@/components/ui/spinner";
import { getActiveCompanyId } from "@/lib/active-company";
import { errorMessage } from "@/lib/api/api-error";
import { useReturnFocus } from "@/lib/use-return-focus";

export const MEDIA_VIEWER_TEXTS = {
  close: "Fechar",
  previous: "Foto anterior",
  next: "Próxima foto",
  loading: "Carregando a foto…",
  failed: "Não foi possível carregar a foto.",
  retry: "Tentar de novo",
} as const;

export type MediaViewerItem = {
  id: string;
  alt: string;
  caption?: string;
  load: (signal: AbortSignal) => Promise<Blob>;
  loadPreview?: (signal: AbortSignal) => Promise<Blob>;
};

export type MediaViewerProps = {
  items: readonly MediaViewerItem[];
  index: number | null;
  onIndexChange: (index: number) => void;
  onClose: () => void;
  onCloseAutoFocus?: (event: Event) => void;
};

export function useBlobUrl(blob: Blob | undefined): string | null {
  const [url, setUrl] = useState<string | null>(null);
  useEffect(() => {
    if (!blob) return;
    const created = URL.createObjectURL(blob);
    queueMicrotask(() => setUrl(created));
    return () => {
      URL.revokeObjectURL(created);
      queueMicrotask(() => setUrl(null));
    };
  }, [blob]);
  return blob ? url : null;
}

function Photo({ item }: { item: MediaViewerItem }) {
  const preview = useQuery({
    queryKey: ["media-viewer", getActiveCompanyId(), "preview", item.id],
    queryFn: ({ signal }) => (item.loadPreview ? item.loadPreview(signal) : Promise.reject(new Error("no preview"))),
    enabled: item.loadPreview !== undefined,
    staleTime: Number.POSITIVE_INFINITY,
    gcTime: 0,
    retry: false,
  });
  const whole = useQuery({
    queryKey: ["media-viewer", getActiveCompanyId(), "whole", item.id],
    queryFn: ({ signal }) => item.load(signal),
    staleTime: Number.POSITIVE_INFINITY,
    gcTime: 0,
    retry: false,
  });
  const previewUrl = useBlobUrl(preview.data);
  const wholeUrl = useBlobUrl(whole.data);
  const shown = wholeUrl ?? previewUrl;

  if (whole.isError && !shown) {
    return (
      <div role="alert" className="flex flex-col items-center gap-3 p-6 text-center text-sm">
        <ImageOff aria-hidden="true" className="size-8 text-muted-foreground" />
        <p>{MEDIA_VIEWER_TEXTS.failed}</p>
        <p className="text-muted-foreground">{errorMessage(whole.error)}</p>
        <Button type="button" variant="outline" onClick={() => void whole.refetch()}>
          {MEDIA_VIEWER_TEXTS.retry}
        </Button>
      </div>
    );
  }

  return (
    <div className="relative flex min-h-64 items-center justify-center">
      {shown ? (
        <img
          src={shown}
          alt={item.alt}
          className={`max-h-[70dvh] w-full object-contain ${wholeUrl ? "" : "blur-sm"}`}
        />
      ) : null}
      {wholeUrl ? null : (
        <div role="status" className="absolute inset-0 flex items-center justify-center gap-2 text-sm">
          <Spinner aria-hidden="true" />
          <span className="rounded bg-background/80 px-2 py-1">{MEDIA_VIEWER_TEXTS.loading}</span>
        </div>
      )}
    </div>
  );
}

export function MediaViewer({ items, index, onIndexChange, onClose, onCloseAutoFocus }: MediaViewerProps) {
  const item = index === null ? undefined : items[index];
  const open = item !== undefined && index !== null;
  const total = items.length;
  const position = index ?? 0;
  const returnFocus = useReturnFocus(onCloseAutoFocus);

  const move = (delta: number) => {
    const next = position + delta;
    if (next >= 0 && next < total) onIndexChange(next);
  };

  return (
    <Dialog open={open} onOpenChange={(next) => (next ? undefined : onClose())}>
      <DialogContent
        className="h-dvh max-w-none gap-3 overflow-y-auto rounded-none max-sm:max-h-dvh max-sm:rounded-none sm:h-auto sm:max-w-3xl sm:rounded-lg"
        onOpenAutoFocus={returnFocus.onOpenAutoFocus}
        onCloseAutoFocus={returnFocus.onCloseAutoFocus}
        onKeyDown={(event) => {
          if (event.key === "ArrowLeft") move(-1);
          else if (event.key === "ArrowRight") move(1);
        }}
      >
        <DialogHeader>
          <DialogTitle>{`Foto ${position + 1} de ${total}`}</DialogTitle>
          <DialogDescription>{item?.caption ?? ""}</DialogDescription>
        </DialogHeader>
        {item ? (
          <div className="flex items-center gap-2">
            <Button
              type="button"
              variant="ghost"
              size="icon"
              aria-label={MEDIA_VIEWER_TEXTS.previous}
              disabled={position === 0}
              onClick={() => move(-1)}
              className="shrink-0 max-md:size-11"
            >
              <ArrowLeft aria-hidden="true" />
            </Button>
            <div className="min-w-0 flex-1">
              <Photo key={item.id} item={item} />
            </div>
            <Button
              type="button"
              variant="ghost"
              size="icon"
              aria-label={MEDIA_VIEWER_TEXTS.next}
              disabled={position >= total - 1}
              onClick={() => move(1)}
              className="shrink-0 max-md:size-11"
            >
              <ArrowRight aria-hidden="true" />
            </Button>
          </div>
        ) : null}
      </DialogContent>
    </Dialog>
  );
}
