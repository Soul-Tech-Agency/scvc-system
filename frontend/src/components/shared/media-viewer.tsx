"use client";

import { useQuery } from "@tanstack/react-query";
import { ArrowLeft, ArrowRight, Download, ImageOff, Play, VideoOff } from "lucide-react";
import { useEffect, useRef, useState } from "react";

import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { Progress } from "@/components/ui/progress";
import { Spinner } from "@/components/ui/spinner";
import { getActiveCompanyId } from "@/lib/active-company";
import { errorMessage } from "@/lib/api/api-error";
import { formatFileSize, saveBlob } from "@/lib/files";
import { useReturnFocus } from "@/lib/use-return-focus";

export const MEDIA_VIEWER_TEXTS = {
  close: "Fechar",
  previous: "Foto anterior",
  next: "Próxima foto",
  loading: "Carregando a foto…",
  failed: "Não foi possível carregar a foto.",
  retry: "Tentar de novo",
  previousVideo: "Vídeo anterior",
  nextVideo: "Próximo vídeo",
  wholeVideo: "O vídeo é baixado inteiro antes de tocar. Se puder, use o Wi-Fi.",
  play: "Tocar vídeo",
  loadingVideo: "Baixando o vídeo…",
  failedVideo: "Não foi possível baixar o vídeo.",
  unplayable: "Este navegador não consegue tocar este vídeo.",
  downloadVideo: "Baixar vídeo",
} as const;

type PhotoItem = {
  id: string;
  kind?: "photo";
  alt: string;
  caption?: string;
  load: (signal: AbortSignal) => Promise<Blob>;
  loadPreview?: (signal: AbortSignal) => Promise<Blob>;
};

type VideoItem = {
  id: string;
  kind: "video";
  caption?: string;
  sizeBytes: number;
  load: (
    signal: AbortSignal,
    onProgress: (percent: number) => void,
  ) => Promise<{ blob: Blob; fileName: string | null }>;
};

export type MediaViewerItem = PhotoItem | VideoItem;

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

function Photo({ item }: { item: PhotoItem }) {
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

const VIDEO_BUTTON = "max-w-full max-md:h-auto max-md:min-h-12 max-md:whitespace-normal";

function takeLostFocus(video: HTMLVideoElement | null) {
  if (document.activeElement?.contains(video)) video?.focus();
}

function Video({ item, title }: { item: VideoItem; title: string }) {
  const [asked, setAsked] = useState(false);
  const [percent, setPercent] = useState(0);
  const [unplayable, setUnplayable] = useState(false);
  const { data, error, isFetching, refetch } = useQuery({
    queryKey: ["media-viewer", getActiveCompanyId(), "video", item.id],
    queryFn: ({ signal }) => item.load(signal, setPercent),
    enabled: asked,
    staleTime: Number.POSITIVE_INFINITY,
    gcTime: 0,
    retry: false,
  });
  const url = useBlobUrl(data?.blob);
  const size = formatFileSize(item.sizeBytes);
  const isPlaying = url !== null && !unplayable;
  const Icon = unplayable ? VideoOff : Play;

  return (
    <div className="flex min-h-64 flex-col items-center justify-center gap-3 text-center text-sm">
      {isPlaying ? (
        <video
          ref={takeLostFocus}
          src={url}
          aria-label={title}
          tabIndex={0}
          controls
          playsInline
          autoPlay
          className="max-h-[70dvh] w-full"
          onError={() => setUnplayable(true)}
        />
      ) : (
        <Icon aria-hidden="true" className="size-8 text-muted-foreground" />
      )}
      {unplayable ? <p role="alert">{MEDIA_VIEWER_TEXTS.unplayable}</p> : null}
      {data ? (
        <Button
          type="button"
          variant={unplayable ? "default" : "outline"}
          className={VIDEO_BUTTON}
          onClick={() => saveBlob(data.blob, data.fileName ?? "video")}
        >
          <Download aria-hidden="true" />
          {`${MEDIA_VIEWER_TEXTS.downloadVideo} (${size})`}
        </Button>
      ) : isFetching ? (
        <div className="flex w-full max-w-xs flex-col gap-2">
          <Progress value={percent} aria-hidden="true" className="h-2" />
          <p>
            <span role="status">{MEDIA_VIEWER_TEXTS.loadingVideo}</span>
            <span aria-hidden="true" className="tabular-nums">{` ${percent}%`}</span>
          </p>
        </div>
      ) : (
        <>
          {error ? (
            <div role="alert">
              <p>{MEDIA_VIEWER_TEXTS.failedVideo}</p>
              <p className="text-muted-foreground">{errorMessage(error)}</p>
            </div>
          ) : (
            <p className="text-muted-foreground">{MEDIA_VIEWER_TEXTS.wholeVideo}</p>
          )}
          <Button
            type="button"
            className={VIDEO_BUTTON}
            onClick={() => {
              setPercent(0);
              setAsked(true);
              if (error) void refetch();
            }}
          >
            {error ? MEDIA_VIEWER_TEXTS.retry : `${MEDIA_VIEWER_TEXTS.play} (${size})`}
          </Button>
        </>
      )}
    </div>
  );
}

export function MediaViewer({ items, index, onIndexChange, onClose, onCloseAutoFocus }: MediaViewerProps) {
  const item = index === null ? undefined : items[index];
  const open = item !== undefined && index !== null;
  const total = items.length;
  const position = index ?? 0;
  const isVideo = (at: number) => items[at]?.kind === "video";
  const kind = isVideo(position) ? "Vídeo" : "Foto";
  const place = `${position + 1} de ${total}`;
  const hasBothKinds = items.some((_, at) => isVideo(at) !== isVideo(position));
  const title = hasBothKinds ? `${place} · ${kind}` : `${kind} ${place}`;
  const returnFocus = useReturnFocus(onCloseAutoFocus);
  const content = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const focused = document.activeElement;
    const isLost = focused === document.body || focused?.matches(":disabled");
    if (index !== null && isLost) content.current?.focus();
  }, [index, total]);

  const move = (delta: number) => {
    const next = position + delta;
    if (next >= 0 && next < total) onIndexChange(next);
  };

  return (
    <Dialog open={open} onOpenChange={(next) => (next ? undefined : onClose())}>
      <DialogContent
        ref={content}
        className="h-dvh max-w-none gap-3 overflow-y-auto rounded-none max-sm:max-h-dvh max-sm:rounded-none sm:h-auto sm:max-w-3xl sm:rounded-lg"
        onOpenAutoFocus={returnFocus.onOpenAutoFocus}
        onCloseAutoFocus={returnFocus.onCloseAutoFocus}
        onKeyDown={(event) => {
          if (event.target instanceof HTMLVideoElement) return;
          if (event.key === "ArrowLeft") move(-1);
          else if (event.key === "ArrowRight") move(1);
        }}
      >
        <DialogHeader>
          <DialogTitle>{title}</DialogTitle>
          <DialogDescription>{item?.caption ?? ""}</DialogDescription>
        </DialogHeader>
        {item ? (
          <div className="flex items-center gap-2">
            <Button
              type="button"
              variant="ghost"
              size="icon"
              aria-label={isVideo(position - 1) ? MEDIA_VIEWER_TEXTS.previousVideo : MEDIA_VIEWER_TEXTS.previous}
              disabled={position === 0}
              onClick={() => move(-1)}
              className="shrink-0 max-md:size-11"
            >
              <ArrowLeft aria-hidden="true" />
            </Button>
            <div className="min-w-0 flex-1">
              {item.kind === "video" ? (
                <Video key={item.id} item={item} title={title} />
              ) : (
                <Photo key={item.id} item={item} />
              )}
            </div>
            <Button
              type="button"
              variant="ghost"
              size="icon"
              aria-label={isVideo(position + 1) ? MEDIA_VIEWER_TEXTS.nextVideo : MEDIA_VIEWER_TEXTS.next}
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
