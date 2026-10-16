"use client";

import { Download } from "lucide-react";
import { useState, type ComponentProps, type ReactNode } from "react";

import { PendingButton } from "@/components/shared/pending-button";
import { Button } from "@/components/ui/button";
import { errorMessage, isHandledByTheShell } from "@/lib/api/api-error";
import { apiUrl } from "@/lib/api/client";
import { saveBlob } from "@/lib/files";
import { notify } from "@/lib/notify";
import type { DownloadedFile } from "@/lib/records/invoices";
import { cn } from "@/lib/utils";

export const DOWNLOADING_LABEL = "Baixando…";
export const DOWNLOADED_STATUS = "Arquivo baixado.";

type ButtonLook = Pick<ComponentProps<typeof Button>, "variant" | "size" | "className">;

export function useFileDownload(fetchFile: () => Promise<DownloadedFile>) {
  const [pending, setPending] = useState(false);
  const [status, setStatus] = useState("");

  const download = async () => {
    if (pending) return;
    setPending(true);
    setStatus("");
    try {
      const { blob, fileName } = await fetchFile();
      saveBlob(blob, fileName);
      setStatus(DOWNLOADED_STATUS);
    } catch (error) {
      if (!isHandledByTheShell(error)) notify.error(errorMessage(error));
    } finally {
      setPending(false);
    }
  };

  return { download, pending, status };
}

export function DownloadButton({
  fetchFile,
  children,
  variant = "outline",
  size,
  className,
}: ButtonLook & {
  fetchFile: () => Promise<DownloadedFile>;
  children: ReactNode;
}) {
  const { download, pending, status } = useFileDownload(fetchFile);

  return (
    <span data-slot="download-button" className="relative inline-flex">
      <PendingButton
        type="button"
        variant={variant}
        size={size}
        pending={pending}
        pendingLabel={DOWNLOADING_LABEL}
        onClick={() => void download()}
        className={cn("grow", className)}
      >
        <Download aria-hidden="true" />
        {children}
      </PendingButton>
      <span role="status" className="sr-only">
        {status}
      </span>
    </span>
  );
}

export function FileDownloadLink({
  path,
  children,
  variant = "outline",
  size,
  className,
}: ButtonLook & {
  path: string;
  children: ReactNode;
}) {
  return (
    <Button asChild variant={variant} size={size} className={className}>
      <a href={apiUrl(path)}>
        <Download aria-hidden="true" />
        {children}
      </a>
    </Button>
  );
}
