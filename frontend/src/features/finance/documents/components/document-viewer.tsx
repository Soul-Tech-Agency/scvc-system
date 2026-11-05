"use client";

import { Download, ImageOff } from "lucide-react";
import { useEffect, useState } from "react";

import { useBlobUrl } from "@/components/shared/media-viewer";
import { PendingButton } from "@/components/shared/pending-button";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { Skeleton } from "@/components/ui/skeleton";
import { saveBlob } from "@/lib/files";
import { errorMessage, isHandledByTheShell } from "@/lib/api/api-error";
import { notify } from "@/lib/notify";

import { fetchDocumentFile } from "../api/documents";
import type { FinanceDocument } from "../api/types";

export const VIEWER_TEXTS = {
  failed: "Não foi possível abrir o arquivo.",
  retry: "Tentar de novo",
  download: "Baixar",
  downloading: "Baixando…",
  downloaded: "Arquivo baixado.",
  blocked: "O navegador bloqueou a nova aba. Use o botão Baixar.",
  close: "Fechar",
} as const;

export type OpenMode = "image" | "pdf" | "download";

export function modeOf(document: Pick<FinanceDocument, "current_version">): OpenMode {
  const type = document.current_version.content_type.toLowerCase();
  if (type === "image/jpeg" || type === "image/png") return "image";
  if (type === "application/pdf") return "pdf";
  return "download";
}

export function displayName(document: Pick<FinanceDocument, "original_name" | "file_name">): string {
  return document.original_name ?? document.file_name;
}

export async function downloadDocument(document: Pick<FinanceDocument, "id" | "file_name">, version: number | null = null) {
  const file = await fetchDocumentFile(document.id, { version });
  saveBlob(file.blob, file.fileName ?? document.file_name);
}

export function useDocumentDownload(document: Pick<FinanceDocument, "id" | "file_name">) {
  const [pending, setPending] = useState(false);
  const [status, setStatus] = useState("");
  const download = async () => {
    if (pending) return;
    setPending(true);
    setStatus("");
    try {
      await downloadDocument(document);
      setStatus(VIEWER_TEXTS.downloaded);
    } catch (error) {
      if (!isHandledByTheShell(error)) notify.error(errorMessage(error));
    } finally {
      setPending(false);
    }
  };
  return { download, pending, status };
}

/** A PDF opens in a new tab opened on the click itself, so the pop-up blocker lets it through. */
export async function openPdfInNewTab(document: Pick<FinanceDocument, "id" | "file_name">): Promise<"opened" | "blocked"> {
  const tab = window.open("", "_blank");
  if (!tab) return "blocked";
  tab.opener = null;
  try {
    const file = await fetchDocumentFile(document.id);
    const url = URL.createObjectURL(new Blob([file.blob], { type: "application/pdf" }));
    tab.location.href = url;
    window.setTimeout(() => URL.revokeObjectURL(url), 60_000);
    return "opened";
  } catch (error) {
    tab.close();
    throw error;
  }
}

function ImageBody({ document }: { document: FinanceDocument }) {
  const [blob, setBlob] = useState<Blob | null>(null);
  const [failure, setFailure] = useState<string | null>(null);
  const [attempt, setAttempt] = useState(0);
  const url = useBlobUrl(blob ?? undefined);

  useEffect(() => {
    const controller = new AbortController();
    fetchDocumentFile(document.id, { preview: true, signal: controller.signal }).then(
      (file) => {
        setFailure(null);
        setBlob(file.blob);
      },
      (error: unknown) => {
        if (controller.signal.aborted) return;
        setFailure(errorMessage(error));
      },
    );
    return () => controller.abort();
  }, [document.id, attempt]);

  if (failure !== null) {
    return (
      <div role="alert" className="flex flex-col items-center gap-3 p-6 text-center text-sm">
        <ImageOff aria-hidden="true" className="size-8 text-muted-foreground" />
        <p>{VIEWER_TEXTS.failed}</p>
        <p className="text-muted-foreground">{failure}</p>
        <Button
          type="button"
          variant="outline"
          onClick={() => {
            setFailure(null);
            setBlob(null);
            setAttempt((value) => value + 1);
          }}
        >
          {VIEWER_TEXTS.retry}
        </Button>
      </div>
    );
  }
  if (!url) return <Skeleton className="h-64 w-full" aria-label="Carregando o arquivo" role="status" />;
  return (
    <div className="flex items-center justify-center rounded-md bg-muted">
      {/* eslint-disable-next-line @next/next/no-img-element -- a blob: URL of a private file */}
      <img src={url} alt={`Imagem de ${displayName(document)}`} className="max-h-[70dvh] w-full object-contain" />
    </div>
  );
}

export function DocumentViewer({
  document,
  open,
  onClose,
  onCloseAutoFocus,
}: {
  document: FinanceDocument;
  open: boolean;
  onClose: () => void;
  onCloseAutoFocus?: (event: Event) => void;
}) {
  const { download, pending, status } = useDocumentDownload(document);
  return (
    <Dialog open={open} onOpenChange={(next) => (next ? undefined : onClose())}>
      <DialogContent
        className="h-dvh max-w-none gap-3 overflow-y-auto rounded-none sm:h-auto sm:max-w-3xl sm:rounded-lg"
        onCloseAutoFocus={onCloseAutoFocus}
      >
        <DialogHeader>
          <DialogTitle className="wrap-anywhere">{displayName(document)}</DialogTitle>
          <DialogDescription>{document.file_name}</DialogDescription>
        </DialogHeader>
        {open ? <ImageBody document={document} /> : null}
        <DialogFooter>
          <Button type="button" variant="outline" onClick={onClose}>
            {VIEWER_TEXTS.close}
          </Button>
          <PendingButton type="button" pending={pending} pendingLabel={VIEWER_TEXTS.downloading} onClick={() => void download()}>
            <Download aria-hidden="true" />
            {VIEWER_TEXTS.download}
          </PendingButton>
        </DialogFooter>
        <p role="status" className="sr-only">
          {status}
        </p>
      </DialogContent>
    </Dialog>
  );
}
