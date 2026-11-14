"use client";

import { CircleAlert } from "lucide-react";
import { useState } from "react";

import { FileInput, fileProblem } from "@/components/shared/file-input";
import { PendingButton } from "@/components/shared/pending-button";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { errorMessage, isApiError, isHandledByTheShell, isNetworkError, isTimeoutOrBusy } from "@/lib/api/api-error";
import { isInvalidNumber, type FileFieldValue } from "@/lib/form-schemas";
import { notify } from "@/lib/notify";

import { attachRunDocument } from "../api/runs";

export const RUN_PDF_TEXTS = {
  label: "PDF do contador",
  attach: "Anexar PDF",
  sending: (percent: number) => `Enviando… ${percent}%`,
  attached: "PDF do contador anexado.",
  nothingStored: "Nada foi guardado deste arquivo.",
  retry: "Tentar de novo",
  choose: "Escolha o arquivo PDF.",
  type: "Use um arquivo PDF.",
  tooLarge: "O arquivo passa de 20 MB. Escolha um menor.",
  empty: "O arquivo está vazio.",
};

export const RUN_PDF_ACCEPT = ".pdf";
export const RUN_PDF_MAX_BYTES = 20 * 1024 * 1024;

const MESSAGES = { type: RUN_PDF_TEXTS.type, tooLarge: RUN_PDF_TEXTS.tooLarge, empty: RUN_PDF_TEXTS.empty };

export function RunPdfUpload({ runId, onAttached }: { runId: string; onAttached: () => Promise<unknown> }) {
  const [file, setFile] = useState<FileFieldValue>(null);
  const [fieldError, setFieldError] = useState<string | null>(null);
  const [failure, setFailure] = useState<string | null>(null);
  const [percent, setPercent] = useState<number | null>(null);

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
    try {
      await attachRunDocument(runId, file, ({ loaded, total }) =>
        setPercent(total > 0 ? Math.floor((loaded / total) * 100) : 0),
      );
      setFile(null);
      notify.success(RUN_PDF_TEXTS.attached);
      await onAttached();
    } catch (error) {
      if (isHandledByTheShell(error)) return;
      if (isApiError(error) && error.status === 413) setFieldError(RUN_PDF_TEXTS.tooLarge);
      else if (isApiError(error) && error.status === 422 && error.field) setFieldError(error.message);
      else if (isTimeoutOrBusy(error) || isNetworkError(error)) setFailure(`${errorMessage(error)} ${RUN_PDF_TEXTS.nothingStored}`);
      else setFailure(errorMessage(error));
    } finally {
      setPercent(null);
    }
  };

  return (
    <div className="flex flex-col gap-3">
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
