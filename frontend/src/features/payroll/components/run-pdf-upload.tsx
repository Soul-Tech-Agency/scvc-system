"use client";

import { CircleAlert } from "lucide-react";
import { useState } from "react";

import { FileInput, fileProblem } from "@/components/shared/file-input";
import { PendingButton } from "@/components/shared/pending-button";
import { UploadFileRow } from "@/components/shared/upload-file-row";
import { UploadQueueFooter } from "@/components/shared/upload-queue-parts";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { errorMessage, isApiError, isHandledByTheShell, isNetworkError, isTimeoutOrBusy } from "@/lib/api/api-error";
import { formatCalendarDate } from "@/lib/formatters";
import { isInvalidNumber, type FileFieldValue } from "@/lib/form-schemas";
import { notify } from "@/lib/notify";
import { mayBeStored } from "@/lib/upload-view";
import { useFileUpload } from "@/lib/use-file-upload";
import { useUploadComeback } from "@/lib/use-upload-session";

import { attachRunDocument, type AttachedRunDocument } from "../api/runs";

export const RUN_PDF_TEXTS = {
  label: "PDF do contador",
  attach: "Anexar PDF",
  sending: (percent: number) => `Enviando… ${percent}%`,
  attached: "PDF do contador anexado.",
  alreadyAttached: null as ((date: string) => string) | null,
  nothingStored: "Nada foi guardado deste arquivo.",
  retry: "Tentar de novo",
  choose: "Escolha o arquivo PDF.",
  type: "Use um arquivo PDF.",
  tooLarge: "O arquivo passa de 20 MB. Escolha um menor.",
  empty: "O arquivo está vazio.",
};

export function attachedNotice(
  { document, alreadyAttached }: AttachedRunDocument,
  repeated: ((date: string) => string) | null = RUN_PDF_TEXTS.alreadyAttached,
): string {
  if (!alreadyAttached || !repeated || !document.document_date) return RUN_PDF_TEXTS.attached;
  return repeated(formatCalendarDate(document.document_date));
}

export const RUN_PDF_ACCEPT = ".pdf";
export const RUN_PDF_MAX_BYTES = 20 * 1024 * 1024;

const MESSAGES = { type: RUN_PDF_TEXTS.type, tooLarge: RUN_PDF_TEXTS.tooLarge, empty: RUN_PDF_TEXTS.empty };

export function RunPdfUpload({ runId, onAttached }: { runId: string; onAttached: () => Promise<unknown> }) {
  const [file, setFile] = useState<FileFieldValue>(null);
  const [fieldError, setFieldError] = useState<string | null>(null);
  const [failure, setFailure] = useState<string | null>(null);
  const [percent, setPercent] = useState<number | null>(null);

  const upload = useFileUpload("payroll_run_document");
  const { view } = upload;
  const [asking, setAsking] = useState(false);

  const send = async () => {
    setFailure(null);
    if (!(file instanceof File)) {
      setFieldError(isInvalidNumber(file) ? file.invalid : RUN_PDF_TEXTS.choose);
      return;
    }
    const problem = fileProblem(file, { accept: RUN_PDF_ACCEPT, maxBytes: RUN_PDF_MAX_BYTES, messages: MESSAGES });
    if (problem) {
      setFieldError(problem);
      return;
    }
    setFieldError(null);
    setPercent(0);
    const { signal } = upload.start(file.size);
    try {
      const attached = await attachRunDocument(runId, file, {
        signal: upload.staged ? signal : undefined,
        companyId: upload.companyId,
        onUpload: upload.onUpload,
        onProgress: ({ loaded, total }) => setPercent(total > 0 ? Math.floor((loaded / total) * 100) : 0),
      });
      upload.reset();
      setFile(null);
      notify.success(attachedNotice(attached));
      await onAttached();
    } catch (error) {
      if (upload.stopped(error)) return;
      if (isHandledByTheShell(error)) return;
      if (isApiError(error) && error.status === 413) setFieldError(RUN_PDF_TEXTS.tooLarge);
      else if (isApiError(error) && error.status === 422 && error.field) setFieldError(error.message);
      else if (isNetworkError(error)) setFailure(errorMessage(error));
      else if (isTimeoutOrBusy(error)) setFailure(`${errorMessage(error)} ${RUN_PDF_TEXTS.nothingStored}`);
      else setFailure(errorMessage(error));
    } finally {
      setPercent(null);
    }
  };
  useUploadComeback(view?.status === "interrupted", () => void send(), asking);

  const cancel = async () => {
    await upload.cancel();
    if (mayBeStored(view)) await onAttached();
  };

  return (
    <div className="flex flex-col gap-3" data-upload-host="">
      {view && file instanceof File ? (
        <UploadFileRow
          as="div"
          name={file.name}
          kindLabel="PDF"
          view={view}
          onRetry={() => void send()}
          onRestart={() => void send()}
          onCancel={cancel}
          onAsking={setAsking}
          onRemove={() => {
            upload.reset();
            setFile(null);
          }}
        />
      ) : (
        <div className="flex flex-col gap-2 sm:flex-row sm:items-start">
          <div className="flex flex-col gap-1 sm:w-96">
            <label htmlFor="run-pdf-file" className="sr-only">
              {RUN_PDF_TEXTS.label}
            </label>
            <FileInput
              id="run-pdf-file"
              aria-invalid={fieldError ? true : undefined}
              aria-describedby={fieldError ? "run-pdf-error" : undefined}
              value={file}
              onChange={(next) => {
                setFile(next);
                setFieldError(null);
              }}
              accept={RUN_PDF_ACCEPT}
              maxBytes={RUN_PDF_MAX_BYTES}
              messages={MESSAGES}
              disabled={percent !== null}
            />
            {fieldError ? (
              <p id="run-pdf-error" role="alert" className="text-sm text-destructive">
                {fieldError}
              </p>
            ) : null}
          </div>
          <PendingButton
            type="button"
            className="max-sm:h-11"
            pending={percent !== null}
            pendingLabel={RUN_PDF_TEXTS.sending(percent ?? 0)}
            onClick={() => void send()}
          >
            {RUN_PDF_TEXTS.attach}
          </PendingButton>
        </div>
      )}
      {upload.staged ? (
        <UploadQueueFooter uploads={view && file instanceof File ? [{ key: "file", name: file.name, view }] : []} />
      ) : null}
      {failure ? (
        <Alert variant="destructive" role="alert">
          <CircleAlert aria-hidden="true" />
          <AlertDescription className="flex flex-col items-start gap-2">
            <p>{failure}</p>
            <Button type="button" variant="outline" className="text-foreground" onClick={() => void send()}>
              {RUN_PDF_TEXTS.retry}
            </Button>
          </AlertDescription>
        </Alert>
      ) : null}
    </div>
  );
}
