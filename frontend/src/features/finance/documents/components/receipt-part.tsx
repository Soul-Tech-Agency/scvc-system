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
import type { FileFieldValue } from "@/lib/form-schemas";
import { notify } from "@/lib/notify";
import { useUploadComeback } from "@/lib/use-upload-session";

import { checkDuplicates, createDocument } from "../api/documents";
import { refreshAfterDocumentChange, useLinkDocument } from "../api/hooks";
import type { DocumentType, DuplicateHit } from "../api/types";
import { classifyAttachError, type AttachFailure } from "../lib/attach-errors";
import {
  emptyValues,
  specsOf,
  toApiFields,
  validateFields,
  type FieldErrors,
  type FieldValue,
  type FieldValueMap,
} from "../lib/field-specs";
import { useKeyRing, type KeyRing } from "../lib/idempotency";
import { ACCEPT_NO_XML, FILE_MESSAGES, FILE_MESSAGES_NO_XML, MAX_BYTES, SETTLEMENT_DOCUMENT_TYPES, TYPE_LABELS } from "../lib/labels";
import { DocumentPhotoError, prepareUpload } from "../lib/photo";
import { sha256Hex } from "@/lib/sha256";
import { DocumentFields } from "./document-fields";
import { DuplicateNotice, mergeHits } from "./duplicate-notice";
import { FieldBox } from "./field-box";

export const RECEIPT_TEXTS = {
  toggle: "Comprovante",
  choose: "PDF, JPG, PNG ou HEIC, até 20 MB",
  type: "Tipo",
  data: "Dados do comprovante",
  preparing: "Preparando o arquivo…",
  sending: "Enviando o comprovante…",
  done: "Baixa registrada. Comprovante anexado.",
  withoutReceipt: "Baixa registrada. Sem comprovante.",
  failedTitle: "O comprovante não foi enviado.",
  failedBody: "A baixa está salva. Você pode tentar enviar de novo agora ou anexar depois, na conta.",
  attachLater: "A baixa está salva. Anexe o comprovante depois, na conta.",
  close: "Fechar sem o comprovante",
  retry: "Tentar enviar de novo",
  retrying: "Enviando…",
  registered: "Baixa registrada",
  linked: "Comprovante vinculado.",
  interrupted: (percent: number) => `O envio do comprovante foi interrompido em ${percent}%. A baixa está salva.`,
} as const;

export type ReceiptSnapshot = {
  file: File | null;
  capturedAt: string | null;
  sha256: string | null;
  type: DocumentType;
  values: FieldValueMap;
};

export type ReceiptDraft = ReceiptSnapshot & {
  fileError: string | null;
  errors: FieldErrors;
  preparing: boolean;
  hits: DuplicateHit[];
  restrictedCount: number;
  ring: KeyRing;
  setType: (type: DocumentType) => void;
  setValue: (name: string, value: FieldValue) => void;
  chooseFile: (value: FileFieldValue) => Promise<void>;
  validate: () => boolean;
};

export function useReceiptDraft(): ReceiptDraft {
  const [file, setFile] = useState<File | null>(null);
  const [capturedAt, setCapturedAt] = useState<string | null>(null);
  const [sha256, setSha256] = useState<string | null>(null);
  const [fileError, setFileError] = useState<string | null>(null);
  const [type, setTypeState] = useState<DocumentType>("comprovante");
  const [values, setValues] = useState<FieldValueMap>(() => emptyValues("comprovante"));
  const [errors, setErrors] = useState<FieldErrors>({});
  const [preparing, setPreparing] = useState(false);
  const [hits, setHits] = useState<DuplicateHit[]>([]);
  const [restrictedCount, setRestrictedCount] = useState(0);
  const ring = useKeyRing();

  const chooseFile = async (value: FileFieldValue) => {
    setHits([]);
    setRestrictedCount(0);
    setSha256(null);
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
    setPreparing(true);
    try {
      const prepared = await prepareUpload(value);
      setFile(prepared.file);
      setCapturedAt(prepared.capturedAt);
      const digest = await sha256Hex(prepared.file);
      setSha256(digest);
      if (digest) {
        try {
          const found = await checkDuplicates({ sha256: digest });
          setHits(found.duplicates);
          setRestrictedCount(found.restricted_count);
        } catch {
          setHits([]);
        }
      }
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

  return { file, capturedAt, sha256, type, values, fileError, errors, preparing, hits, restrictedCount, ring, setType, setValue, chooseFile, validate };
}

export function receiptSignature(snapshot: ReceiptSnapshot, flags: string): string {
  const identity = snapshot.sha256 ?? `${snapshot.file?.name}:${snapshot.file?.size}:${snapshot.file?.lastModified}`;
  return JSON.stringify([identity, snapshot.type, snapshot.values, flags]);
}

export async function uploadReceipt(
  settlementId: string,
  snapshot: ReceiptSnapshot,
  idempotencyKey: string,
  { signal, confirmDuplicate = false }: { signal?: AbortSignal; confirmDuplicate?: boolean } = {},
) {
  if (!snapshot.file) throw new Error("no file");
  return createDocument(
    {
      type: snapshot.type,
      fields: toApiFields(snapshot.type, snapshot.values),
      links: [{ target: "settlement", id: settlementId }],
      file: snapshot.file,
      capturedAt: snapshot.capturedAt,
      confirmDuplicate,
      idempotencyKey,
    },
    { signal },
  );
}

export function ReceiptPart({ draft, disabled }: { draft: ReceiptDraft; disabled: boolean }) {
  const [open, setOpen] = useState(false);
  const [dataOpen, setDataOpen] = useState(false);
  const shown = open || draft.file !== null || draft.fileError !== null;
  const dataShown = dataOpen || Object.values(draft.errors).some(Boolean);
  const busy = disabled || draft.preparing;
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
              disabled={busy}
            />
          )}
        </FieldBox>
        {draft.preparing ? <p role="status" className="text-sm">{RECEIPT_TEXTS.preparing}</p> : null}
        <DuplicateNotice hits={draft.hits} restrictedCount={draft.restrictedCount} />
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
            <DocumentFields type={draft.type} values={draft.values} errors={draft.errors} locked={new Set()} derived={new Set()} disabled={disabled} onChange={draft.setValue} />
          </CollapsibleContent>
        </Collapsible>
      </CollapsibleContent>
    </Collapsible>
  );
}

export type ReceiptFailure = {
  settlementId: string;
  titleId: string;
  snapshot: ReceiptSnapshot;
  ring: KeyRing;
  failure: AttachFailure;
};

const STOPS: ReadonlySet<AttachFailure["kind"]> = new Set(["forbidden", "gone", "restricted_note", "conflicting_content", "verified_xml_available", "conflict"]);

function canRetry(failure: AttachFailure): boolean {
  if (STOPS.has(failure.kind)) return false;
  if (failure.kind === "field") return failure.field !== "file";
  return failure.kind !== "duplicate";
}

export function ReceiptRetryView({
  failure,
  onSuccess,
  onGiveUp,
  onBusy,
}: {
  failure: ReceiptFailure;
  onSuccess: () => void;
  onGiveUp: () => void;
  onBusy: (busy: boolean) => void;
}) {
  const queryClient = useQueryClient();
  const link = useLinkDocument();
  const alert = useRef<HTMLDivElement>(null);
  const controller = useRef<AbortController | null>(null);
  const [pending, setPending] = useState(false);
  const [current, setCurrent] = useState<AttachFailure>(failure.failure);
  const [values, setValues] = useState<FieldValueMap>(failure.snapshot.values);
  const [errors, setErrors] = useState<FieldErrors>(() => fieldErrorOf(failure.failure));

  useEffect(() => {
    alert.current?.focus();
  }, [current]);

  useEffect(() => () => controller.current?.abort(), []);

  const run = async (action: () => Promise<void>) => {
    if (pending) return;
    setPending(true);
    onBusy(true);
    try {
      await action();
      await refreshAfterDocumentChange(queryClient);
      onSuccess();
    } catch (error) {
      const next = classifyAttachError(error);
      if (next.kind === "key_reused") failure.ring.reset();
      setErrors(fieldErrorOf(next));
      setCurrent(next);
    } finally {
      setPending(false);
      onBusy(false);
    }
  };

  const send = (confirmDuplicate: boolean) => {
    const problems = validateFields(failure.snapshot.type, values);
    if (Object.keys(problems).length > 0) {
      setErrors(problems);
      return Promise.resolve();
    }
    return run(async () => {
      const snapshot = { ...failure.snapshot, values };
      const key = failure.ring.keyFor(receiptSignature(snapshot, String(confirmDuplicate)));
      controller.current = new AbortController();
      await uploadReceipt(failure.settlementId, snapshot, key, { signal: controller.current.signal, confirmDuplicate });
      notify.success(RECEIPT_TEXTS.done);
    });
  };

  useUploadComeback(current.kind === "interrupted" && !pending, () => void send(false));

  const linkSame = (hit: DuplicateHit) =>
    run(async () => {
      await link.mutateAsync({ id: hit.document_id, links: [{ target: "settlement", id: failure.settlementId }] });
      notify.success(RECEIPT_TEXTS.linked);
    });

  const editable = current.kind === "field" && current.field !== "file";
  const retry = canRetry(current);

  return (
    <div className="flex flex-col gap-4">
      <Alert ref={alert} variant="warning" role="alert" tabIndex={-1}>
        <TriangleAlert aria-hidden="true" />
        <AlertDescription className="flex flex-col gap-1">
          {current.kind === "interrupted" ? (
            <p className="font-medium">{RECEIPT_TEXTS.interrupted(current.percent)}</p>
          ) : (
            <>
              <p className="font-medium">{RECEIPT_TEXTS.failedTitle}</p>
              <p>{retry || current.kind === "duplicate" ? RECEIPT_TEXTS.failedBody : RECEIPT_TEXTS.attachLater}</p>
              {current.kind !== "duplicate" && !editable ? <p>{current.message}</p> : null}
            </>
          )}
        </AlertDescription>
      </Alert>
      {current.kind === "duplicate" ? (
        <DuplicateNotice
          hits={mergeHits(current.hits)}
          onLinkSame={(hit) => void linkSame(hit)}
          onAttachAnyway={() => void send(true)}
          disabled={pending}
        />
      ) : null}
      {editable || specsOf(failure.snapshot.type).some((spec) => errors[spec.name]) ? (
        <DocumentFields
          type={failure.snapshot.type}
          values={values}
          errors={errors}
          locked={new Set()}
          derived={new Set()}
          disabled={pending}
          onChange={(name, value) => {
            setValues((old) => ({ ...old, [name]: value }));
            setErrors((old) => ({ ...old, [name]: "" }));
          }}
        />
      ) : null}
      <div className="flex flex-col-reverse gap-2 sm:flex-row sm:justify-end">
        <Button type="button" variant="outline" disabled={pending} onClick={onGiveUp} className="max-sm:h-11">
          {RECEIPT_TEXTS.close}
        </Button>
        {retry ? (
          <PendingButton type="button" pending={pending} pendingLabel={RECEIPT_TEXTS.retrying} onClick={() => void send(false)} className="max-sm:h-11">
            {RECEIPT_TEXTS.retry}
          </PendingButton>
        ) : null}
      </div>
    </div>
  );
}

function fieldErrorOf(failure: AttachFailure): FieldErrors {
  return failure.kind === "field" && failure.field !== "file" ? { [failure.field]: failure.message } : {};
}
