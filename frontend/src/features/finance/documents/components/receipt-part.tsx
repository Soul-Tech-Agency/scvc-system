"use client";

import { useQueryClient } from "@tanstack/react-query";
import { ChevronRight, TriangleAlert } from "lucide-react";
import { useEffect, useRef, useState } from "react";

import { FileInput } from "@/components/shared/file-input";
import { PendingButton } from "@/components/shared/pending-button";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Collapsible, CollapsibleContent, CollapsibleTrigger } from "@/components/ui/collapsible";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { errorMessage, isApiError } from "@/lib/api/api-error";
import type { FileFieldValue } from "@/lib/form-schemas";
import { notify } from "@/lib/notify";

import { createDocument } from "../api/documents";
import { refreshAfterDocumentChange } from "../api/hooks";
import type { DocumentType } from "../api/types";
import {
  emptyValues,
  toApiFields,
  validateFields,
  type FieldErrors,
  type FieldValue,
  type FieldValueMap,
} from "../lib/field-specs";
import { ACCEPT_NO_XML, FILE_MESSAGES, FILE_MESSAGES_NO_XML, MAX_BYTES, SETTLEMENT_DOCUMENT_TYPES, TYPE_LABELS } from "../lib/labels";
import { DocumentPhotoError, isPhotoFile, preparePhoto } from "../lib/photo";
import { DocumentFields } from "./document-fields";
import { FieldBox } from "./field-box";

export const RECEIPT_TEXTS = {
  toggle: "Comprovante",
  choose: "PDF, JPG, PNG ou HEIC, até 20 MB",
  type: "Tipo",
  data: "Dados do comprovante",
  preparing: "Preparando a foto…",
  sending: "Enviando o comprovante…",
  done: "Baixa registrada. Comprovante anexado.",
  withoutReceipt: "Baixa registrada. Sem comprovante.",
  failedTitle: "O comprovante não foi enviado.",
  failedBody: "A baixa está salva. Você pode tentar enviar de novo agora ou anexar depois, na conta.",
  close: "Fechar sem o comprovante",
  retry: "Tentar enviar de novo",
  retrying: "Enviando…",
  registered: "Baixa registrada",
} as const;

export type ReceiptDraft = {
  file: File | null;
  capturedAt: string | null;
  fileError: string | null;
  type: DocumentType;
  values: FieldValueMap;
  errors: FieldErrors;
  preparing: boolean;
  setType: (type: DocumentType) => void;
  setValue: (name: string, value: FieldValue) => void;
  chooseFile: (value: FileFieldValue) => Promise<void>;
  validate: () => boolean;
};

export function useReceiptDraft(): ReceiptDraft {
  const [file, setFile] = useState<File | null>(null);
  const [capturedAt, setCapturedAt] = useState<string | null>(null);
  const [fileError, setFileError] = useState<string | null>(null);
  const [type, setTypeState] = useState<DocumentType>("comprovante");
  const [values, setValues] = useState<FieldValueMap>(() => emptyValues("comprovante"));
  const [errors, setErrors] = useState<FieldErrors>({});
  const [preparing, setPreparing] = useState(false);

  const chooseFile = async (value: FileFieldValue) => {
    if (value === null) {
      setFile(null);
      setCapturedAt(null);
      setFileError(null);
      return;
    }
    if (!(value instanceof File)) {
      setFile(null);
      setFileError(value.invalid);
      return;
    }
    setFileError(null);
    if (!isPhotoFile(value)) {
      setFile(value);
      setCapturedAt(null);
      return;
    }
    setPreparing(true);
    try {
      const prepared = await preparePhoto(value);
      setFile(prepared.file);
      setCapturedAt(prepared.capturedAt);
    } catch (error) {
      setFile(null);
      setFileError(error instanceof DocumentPhotoError ? error.message : FILE_MESSAGES_NO_XML.type);
    } finally {
      setPreparing(false);
    }
  };

  const setType = (next: DocumentType) => {
    const fresh = emptyValues(next);
    for (const name of Object.keys(fresh)) if (name in values) fresh[name] = values[name];
    setTypeState(next);
    setValues(fresh);
    setErrors({});
  };

  const setValue = (name: string, value: FieldValue) => {
    setValues((old) => ({ ...old, [name]: value }));
    setErrors((old) => (old[name] ? { ...old, [name]: "" } : old));
  };

  const validate = () => {
    const next = validateFields(type, values);
    setErrors(next);
    return Object.keys(next).length === 0;
  };

  return { file, capturedAt, fileError, type, values, errors, preparing, setType, setValue, chooseFile, validate };
}

export async function uploadReceipt(
  settlementId: string,
  draft: Pick<ReceiptDraft, "file" | "capturedAt" | "type" | "values">,
  idempotencyKey: string,
  signal?: AbortSignal,
) {
  if (!draft.file) throw new Error("no file");
  return createDocument(
    {
      type: draft.type,
      fields: toApiFields(draft.type, draft.values),
      links: [{ target: "settlement", id: settlementId }],
      file: draft.file,
      capturedAt: draft.capturedAt,
      idempotencyKey,
    },
    { signal },
  );
}

/** The optional "Comprovante" part of the Dar baixa dialog. Not drawn when the member may not attach. */
export function ReceiptPart({ draft, disabled }: { draft: ReceiptDraft; disabled: boolean }) {
  const [open, setOpen] = useState(false);
  const [dataOpen, setDataOpen] = useState(false);
  const shown = open || draft.file !== null || draft.fileError !== null;
  const dataShown = dataOpen || Object.values(draft.errors).some(Boolean);
  return (
    <Collapsible open={shown} onOpenChange={setOpen} className="flex flex-col gap-1">
      <CollapsibleTrigger asChild>
        <Button type="button" variant="ghost" className="group -ml-2.5 self-start max-md:h-11">
          <ChevronRight aria-hidden="true" data-icon="inline-start" className="transition-transform group-data-[state=open]:rotate-90 motion-reduce:transition-none" />
          {`${RECEIPT_TEXTS.toggle} (opcional)`}
        </Button>
      </CollapsibleTrigger>
      <CollapsibleContent className="flex flex-col gap-3 pt-2">
        <FieldBox label="Arquivo do comprovante" optional error={draft.fileError} helper={RECEIPT_TEXTS.choose}>
          {(props) => (
            <FileInput
              {...props}
              value={draft.fileError && !draft.file ? { invalid: draft.fileError } : draft.file}
              onChange={(value) => void draft.chooseFile(value)}
              accept={ACCEPT_NO_XML}
              maxBytes={MAX_BYTES}
              messages={{ type: FILE_MESSAGES_NO_XML.type, tooLarge: FILE_MESSAGES.tooLarge, empty: FILE_MESSAGES.empty }}
              disabled={disabled || draft.preparing}
            />
          )}
        </FieldBox>
        {draft.preparing ? <p role="status" className="text-sm">{RECEIPT_TEXTS.preparing}</p> : null}
        <FieldBox label={RECEIPT_TEXTS.type}>
          {(props) => (
            <Select value={draft.type} onValueChange={(next) => draft.setType(next as DocumentType)} disabled={disabled}>
              <SelectTrigger {...props} className="w-full max-md:h-11">
                <SelectValue />
              </SelectTrigger>
              <SelectContent position="popper" align="start">
                {SETTLEMENT_DOCUMENT_TYPES.map((each) => (
                  <SelectItem key={each} value={each}>
                    {TYPE_LABELS[each]}
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
          )}
        </FieldBox>
        <Collapsible open={dataShown} onOpenChange={setDataOpen}>
          <CollapsibleTrigger asChild>
            <Button type="button" variant="ghost" size="sm" className="group -ml-2.5 max-md:h-11">
              <ChevronRight aria-hidden="true" data-icon="inline-start" className="transition-transform group-data-[state=open]:rotate-90 motion-reduce:transition-none" />
              {RECEIPT_TEXTS.data}
            </Button>
          </CollapsibleTrigger>
          <CollapsibleContent className="pt-2">
            <DocumentFields
              type={draft.type}
              values={draft.values}
              errors={draft.errors}
              locked={new Set()}
              derived={new Set()}
              disabled={disabled}
              onChange={draft.setValue}
            />
          </CollapsibleContent>
        </Collapsible>
      </CollapsibleContent>
    </Collapsible>
  );
}

export type ReceiptFailure = {
  settlementId: string;
  draft: Pick<ReceiptDraft, "file" | "capturedAt" | "type" | "values">;
  idempotencyKey: string;
  message: string | null;
};

/** After the baixa was saved and the file failed: no second baixa can be made from here (AC-3, AC-38). */
export function ReceiptRetryView({
  failure,
  onSuccess,
  onGiveUp,
}: {
  failure: ReceiptFailure;
  onSuccess: () => void;
  onGiveUp: () => void;
}) {
  const queryClient = useQueryClient();
  const alert = useRef<HTMLDivElement>(null);
  const [pending, setPending] = useState(false);
  const [message, setMessage] = useState(failure.message);

  useEffect(() => {
    alert.current?.focus();
  }, [message]);

  const retry = async () => {
    if (pending) return;
    setPending(true);
    try {
      await uploadReceipt(failure.settlementId, failure.draft, failure.idempotencyKey);
      await refreshAfterDocumentChange(queryClient);
      notify.success(RECEIPT_TEXTS.done);
      onSuccess();
    } catch (error) {
      setMessage(isApiError(error) ? errorMessage(error) : null);
    } finally {
      setPending(false);
    }
  };

  return (
    <div className="flex flex-col gap-4">
      <Alert ref={alert} variant="warning" role="alert" tabIndex={-1}>
        <TriangleAlert aria-hidden="true" />
        <AlertDescription className="flex flex-col gap-1">
          <p className="font-medium">{RECEIPT_TEXTS.failedTitle}</p>
          <p>{RECEIPT_TEXTS.failedBody}</p>
          {message ? <p>{message}</p> : null}
        </AlertDescription>
      </Alert>
      <div className="flex flex-col-reverse gap-2 sm:flex-row sm:justify-end">
        <Button type="button" variant="outline" disabled={pending} onClick={onGiveUp} className="max-sm:h-11">
          {RECEIPT_TEXTS.close}
        </Button>
        <PendingButton type="button" pending={pending} pendingLabel={RECEIPT_TEXTS.retrying} onClick={() => void retry()} className="max-sm:h-11">
          {RECEIPT_TEXTS.retry}
        </PendingButton>
      </div>
    </div>
  );
}
