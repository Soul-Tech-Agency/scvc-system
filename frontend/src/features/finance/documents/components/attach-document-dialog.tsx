"use client";

import { useQueryClient } from "@tanstack/react-query";
import { ChevronRight, CircleAlert, ShieldAlert, ShieldCheck } from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";

import { CANCEL_LABEL, ConfirmDialog } from "@/components/shared/confirm-dialog";
import { FileInput } from "@/components/shared/file-input";
import { PendingButton } from "@/components/shared/pending-button";
import { UploadFileRow } from "@/components/shared/upload-file-row";
import { UploadQueueFooter } from "@/components/shared/upload-queue-parts";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Collapsible, CollapsibleContent, CollapsibleTrigger } from "@/components/ui/collapsible";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Label } from "@/components/ui/label";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Spinner } from "@/components/ui/spinner";
import { formatFileSize } from "@/lib/files";
import { LICENSES_PATH } from "@/lib/routes";
import { isApiError } from "@/lib/api/api-error";
import { notify } from "@/lib/notify";
import type { FileFieldValue } from "@/lib/form-schemas";
import { UPLOAD_TEXTS } from "@/lib/upload-texts";
import { isResumable, keptUntil, mayBeStored } from "@/lib/upload-view";
import { useFileUpload } from "@/lib/use-file-upload";
import { useUploadComeback } from "@/lib/use-upload-session";

import { checkDuplicates, createDocument, previewXml, replaceDocument } from "../api/documents";
import { refreshAfterDocumentChange, useLinkDocument, useUpdateDocumentFields } from "../api/hooks";
import type { DocumentTarget, DocumentType, DuplicateHit, FinanceDocument, XmlPreview } from "../api/types";
import { classifyAttachError, type AttachFailure } from "../lib/attach-errors";
import {
  OPEN_BY_DEFAULT,
  changedFields,
  derivedNames,
  emptyValues,
  specsOf,
  toApiFields,
  validateFields,
  valuesFromDocument,
  type FieldErrors,
  type FieldValue,
  type FieldValueMap,
} from "../lib/field-specs";
import {
  ACCEPT_ALL,
  ACCEPT_NO_XML,
  FILE_MESSAGES,
  FILE_MESSAGES_NO_XML,
  MAX_BYTES,
  SETTLEMENT_DOCUMENT_TYPES,
  TITLE_DOCUMENT_TYPES,
  TYPE_LABELS,
  kindLabelOf,
} from "../lib/labels";
import { useKeyRing } from "../lib/idempotency";
import { HEIC_LICENSE_LINK_LABEL } from "../lib/third-party-licenses";
import { DocumentPhotoError, prepareUpload } from "../lib/photo";
import { sha256Hex } from "@/lib/sha256";
import { DocumentFields } from "./document-fields";
import { displayName } from "./document-viewer";
import { DuplicateNotice, DUPLICATE_TEXTS, mergeHits } from "./duplicate-notice";
import { FieldBox } from "./field-box";
import { DocumentTargetPicker, pickerKind, type TargetChoice } from "./target-picker";

export type AttachTarget =
  | { kind: "title"; id: string; label: string }
  | { kind: "settlement" | "card_bill_payment"; id: string; label: string; dateLabel: string };

export type AttachMode = { kind: "attach" } | { kind: "edit"; document: FinanceDocument } | { kind: "replace"; document: FinanceDocument };

export const ATTACH_DIALOG_TEXTS = {
  file: "1. Arquivo",
  type: "2. Tipo do documento",
  data: "3. Dados do documento (opcional)",
  link: "4. Vincular também a",
  linkQuestion: "Este documento vale para mais de uma conta ou baixa?",
  chooseFile: "Escolha o arquivo.",
  chooseType: "Escolha o tipo do documento.",
  typeFromFile: "O tipo vem do arquivo.",
  typeFixed: "O tipo não muda depois de salvo.",
  typeCleared: "Tipo alterado. Os dados do tipo anterior foram limpos.",
  reading: "Lendo a nota…",
  filled: "Dados da nota preenchidos.",
  preparing: "Preparando o arquivo…",
  attach: "Anexar",
  attaching: "Enviando…",
  attachNext: "Anexar e continuar",
  save: "Salvar alterações",
  saving: "Salvando…",
  replace: "Substituir",
  replacing: "Substituindo…",
  attached: "Documento anexado.",
  attachedNext: "Documento anexado. Anexe o próximo.",
  saved: "Documento atualizado.",
  replaced: "Arquivo substituído.",
  linkedSame: "Documento vinculado.",
  cancelled: "Envio cancelado.",
  discardTitle: "Descartar o documento?",
  discardBody: "O arquivo e os dados digitados ainda não foram enviados.",
  discardKept: (until: string) => `O envio fica guardado até ${until}.`,
  discard: "Descartar",
  keep: "Continuar editando",
  replaceNote: "O arquivo anterior fica guardado como versão anterior. Só o dono vê as versões anteriores.",
  replaceShared: (count: number) => `Este documento está ligado a ${count} contas ou baixas. A troca vale para todas.`,
  unverifiedConfirm: "Anexar mesmo assim, com a assinatura não verificada",
  unverifiedNeeded: "Confirme para anexar o XML sem a assinatura verificada.",
  unverified: "Assinatura não verificada",
  unverifiedHelp: "A nota ficará marcada como «Assinatura não verificada».",
  signatureValid: "Assinatura digital verificada.",
  existingNote: "Esta nota já foi importada. O documento será ligado a ela.",
  linkedExisting: "Esta nota já estava anexada; vinculamos a mesma nota a esta conta.",
  refresh: "Atualizar",
  upgrade: "Substituir pela nota verificada",
  linkExisting: "Vincular a nota existente",
  progress: (percent: number) => `Enviando o arquivo: ${percent}%.`,
} as const;

function titleOf(target: AttachTarget, mode: AttachMode): string {
  if (mode.kind === "edit") return `Editar ${TYPE_LABELS[mode.document.type].toLocaleLowerCase("pt-BR")}`;
  if (mode.kind === "replace") return "Substituir arquivo";
  if (target.kind === "card_bill_payment") return `Anexar comprovante ao pagamento de ${target.dateLabel}`;
  return target.kind === "title" ? `Anexar documento a ${target.label}` : `Anexar comprovante à baixa de ${target.dateLabel}`;
}

const CLEAN: LeaveState = { dirty: false, sending: false, until: null };

type LeaveState = { dirty: boolean; sending: boolean; until: string | null };

type SubmitFlags = { confirmDuplicate?: boolean; linkExisting?: boolean; upgradeExisting?: boolean };

type Prompt = { kind: "duplicate"; hits: DuplicateHit[] } | { kind: "conflicting_content" | "verified_xml_available" | "conflict"; message: string } | null;

/** What a new document starts with; the person can change it. */
export type AttachPreset = { type: DocumentType; description: string };

function Form({
  target,
  mode,
  preset,
  existingCount,
  leaving,
  onClose,
  onCancel,
  onLeaveState,
  onDone,
}: {
  target: AttachTarget;
  mode: AttachMode;
  preset?: AttachPreset;
  existingCount: number;
  leaving: boolean;
  onClose: () => void;
  onCancel: () => void;
  onLeaveState: (state: LeaveState) => void;
  onDone: (document: FinanceDocument | null, next: boolean) => void;
}) {
  const queryClient = useQueryClient();
  const editing = mode.kind === "edit";
  const replacing = mode.kind === "replace";
  const current = mode.kind === "attach" ? null : mode.document;
  const allowXml = target.kind === "title" && mode.kind !== "edit";
  const typeOptions = target.kind === "title" ? TITLE_DOCUMENT_TYPES : SETTLEMENT_DOCUMENT_TYPES;

  const [file, setFile] = useState<File | null>(null);
  const [fileError, setFileError] = useState<string | null>(null);
  const [capturedAt, setCapturedAt] = useState<string | null>(null);
  const [preparing, setPreparing] = useState(false);
  const [type, setType] = useState<DocumentType | null>(current?.type ?? preset?.type ?? null);
  const [values, setValues] = useState<FieldValueMap>(() => (current ? valuesFromDocument(current.type, current.fields) : preset ? { ...emptyValues(preset.type), description: preset.description } : {}));
  const [initial] = useState<FieldValueMap>(values);
  const [errors, setErrors] = useState<FieldErrors>({});
  const [preview, setPreview] = useState<XmlPreview | null>(null);
  const [previewing, setPreviewing] = useState(false);
  const [confirmUnverified, setConfirmUnverified] = useState(false);
  const [needsUnverified, setNeedsUnverified] = useState(false);
  const [hits, setHits] = useState<{ file: DuplicateHit[]; key: DuplicateHit[]; tx: DuplicateHit[]; restricted: number }>({ file: [], key: [], tx: [], restricted: 0 });
  const [extra, setExtra] = useState<TargetChoice[]>([]);
  const [linkOpen, setLinkOpen] = useState(false);
  const [dataOpen, setDataOpen] = useState(false);
  const [prompt, setPrompt] = useState<Prompt>(null);
  const [alert, setAlert] = useState<string | null>(null);
  const [submitting, setSubmitting] = useState(false);
  const [percent, setPercent] = useState<number | null>(null);
  const [clicked, setClicked] = useState<"submit" | "next">("submit");
  const [focusTick, setFocusTick] = useState(0);
  const formRef = useRef<HTMLFormElement>(null);
  const [polite, setPolite] = useState("");
  const abort = useRef<AbortController | null>(null);
  const ring = useKeyRing();
  const [fileSha, setFileSha] = useState<string | null>(null);
  const lastStep = useRef(-1);
  const link = useLinkDocument();
  const update = useUpdateDocumentFields();

  const xmlLocked = preview !== null;
  const locked: ReadonlySet<string> = xmlLocked
    ? new Set(specsOf("nota_fiscal").map((spec) => spec.name))
    : new Set((current?.locked_fields ?? []).filter(Boolean));
  const derived = derivedNames(type, values);
  const last = useRef<{ next: boolean; flags: SubmitFlags }>({ next: false, flags: {} });
  const upload = useFileUpload(replacing ? "finance_document_replace" : "finance_document");
  const { view, moving } = upload;
  const uploadUntil = view?.status === "interrupted" ? keptUntil(view) : null;
  const busy = submitting || preparing || previewing || moving;
  const frozen = busy || isResumable(view);
  const [asking, setAsking] = useState(false);
  const fieldsChanged = current !== null && Object.keys(changedFields(current.type, initial, values, locked)).length > 0;
  const dirty = editing ? fieldsChanged : preparing || (replacing ? file !== null || fieldsChanged : file !== null || Object.entries(values).some(([name, v]) => v !== "" && v !== null && v !== undefined && v !== initial[name]) || extra.length > 0);
  const mergedHits = mergeHits(hits.file, hits.key, hits.tx);
  const link_kind = pickerKind(type);

  useEffect(() => () => abort.current?.abort(), []);
  useEffect(() => onLeaveState({ dirty, sending: moving, until: uploadUntil }), [dirty, moving, uploadUntil, onLeaveState]);
  useEffect(() => {
    if (focusTick === 0) return;
    const invalid = formRef.current?.querySelector<HTMLElement>("[aria-invalid='true']");
    invalid?.focus();
    invalid?.scrollIntoView({ block: "center" });
  }, [focusTick]);

  const announce = (text: string) => setPolite(text);

  const chooseFile = async (value: FileFieldValue) => {
    setPrompt(null);
    setAlert(null);
    setPreview(null);
    setNeedsUnverified(false);
    setConfirmUnverified(false);
    setHits((old) => ({ ...old, file: [], restricted: 0 }));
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
    setErrors((old) => ({ ...old, file: "" }));
    let ready = value;
    let captured: string | null = null;
    setPreparing(true);
    announce(ATTACH_DIALOG_TEXTS.preparing);
    try {
      const prepared = await prepareUpload(value);
      ready = prepared.file;
      captured = prepared.capturedAt;
    } catch (error) {
      setPreparing(false);
      setFile(null);
      setFileError(error instanceof DocumentPhotoError ? error.message : FILE_MESSAGES.type);
      return;
    }
    const digest = await sha256Hex(ready);
    setPreparing(false);
    setFileSha(digest);
    setFile(ready);
    setCapturedAt(captured);
    announce(`Arquivo escolhido: ${ready.name}, ${formatFileSize(ready.size)}.`);
    if (ready.name.toLowerCase().endsWith(".xml") && allowXml) {
      setPreviewing(true);
      announce(ATTACH_DIALOG_TEXTS.reading);
      try {
        const result = await previewXml(ready, undefined, upload.companyId);
        setPreview(result);
        setType("nota_fiscal");
        setValues(valuesFromDocument("nota_fiscal", result.fields));
        setHits((old) => ({ ...old, file: result.duplicates ?? [] }));
        setNeedsUnverified(result.signature !== "valid");
        announce(ATTACH_DIALOG_TEXTS.filled);
      } catch (error) {
        setFile(null);
        setFileError(isApiError(error) ? error.message : "Este XML não é uma nota fiscal que o sistema consiga ler.");
      }
      setPreviewing(false);
      return;
    }
    if (digest && !editing) {
      try {
        const found = await checkDuplicates({ sha256: digest }, undefined, upload.companyId);
        setHits((old) => ({ ...old, file: found.duplicates, restricted: found.restricted_count }));
        if (found.duplicates.length > 0) announce(DUPLICATE_TEXTS.found);
      } catch {
        setHits((old) => ({ ...old, file: [] }));
      }
    }
  };

  const changeType = (next: string) => {
    const nextType = next as DocumentType;
    const before = specsOf(type).map((spec) => spec.name);
    const after = specsOf(nextType);
    const kept: FieldValueMap = emptyValues(nextType);
    let cleared = false;
    for (const name of before) {
      if (after.some((spec) => spec.name === name)) kept[name] = values[name];
      else if (values[name] !== "" && values[name] !== null) cleared = true;
    }
    setType(nextType);
    setValues(kept);
    setErrors({});
    if (cleared) announce(ATTACH_DIALOG_TEXTS.typeCleared);
  };

  const change = (name: string, value: FieldValue) => {
    setValues((old) => ({ ...old, [name]: value }));
    setErrors((old) => (old[name] ? { ...old, [name]: "" } : old));
    setAlert(null);
  };

  const blurField = async (name: string) => {
    if (editing || (name !== "access_key" && name !== "transaction_id")) return;
    const text = String(values[name] ?? "");
    if (text === "" || errors[name]) return;
    try {
      const found = await checkDuplicates(
        name === "access_key" ? { access_key: text } : { transaction_id: text },
        undefined,
        upload.companyId,
      );
      setHits((old) => (name === "access_key" ? { ...old, key: found.duplicates } : { ...old, tx: found.duplicates }));
      if (found.duplicates.length > 0) announce(DUPLICATE_TEXTS.found);
    } catch {
      setHits((old) => (name === "access_key" ? { ...old, key: [] } : { ...old, tx: [] }));
    }
  };

  const links: DocumentTarget[] = [{ target: target.kind, id: target.id }, ...extra.map(({ target: kind, id }) => ({ target: kind, id }))];

  const fail = (failure: AttachFailure) => {
    switch (failure.kind) {
      case "gone":
        notify.error(failure.message);
        void refreshAfterDocumentChange(queryClient);
        onClose();
        return;
      case "forbidden":
      case "restricted_note":
        setAlert(failure.message);
        return;
      case "duplicate":
        setPrompt({ kind: "duplicate", hits: failure.hits });
        announce(DUPLICATE_TEXTS.found);
        return;
      case "unverified":
        setNeedsUnverified(true);
        setAlert(failure.message);
        return;
      case "conflicting_content":
      case "verified_xml_available":
      case "conflict":
        setPrompt({ kind: failure.kind, message: failure.message });
        return;
      case "key_reused":
        ring.reset();
        setAlert(failure.message);
        return;
      case "field":
        if (failure.field === "file") setFileError(failure.message);
        else setErrors((old) => ({ ...old, [failure.field]: failure.message }));
        setFocusTick((value) => value + 1);
        if (failure.field === "file" || specsOf(type).some((spec) => spec.name === failure.field)) setDataOpen(true);
        return;
      default:
        setAlert(failure.message);
    }
  };

  const validate = (): boolean => {
    const next = validateFields(type, values, locked.size > 0 ? locked : derived);
    let valid = Object.keys(next).length === 0;
    if (!editing && file === null) {
      setFileError(ATTACH_DIALOG_TEXTS.chooseFile);
      valid = false;
    }
    if (!editing && !replacing && type === null) {
      next.type = ATTACH_DIALOG_TEXTS.chooseType;
      valid = false;
    }
    if (needsUnverified && !confirmUnverified) {
      next.unverified = ATTACH_DIALOG_TEXTS.unverifiedNeeded;
      valid = false;
    }
    setErrors(next);
    if (!valid) {
      setDataOpen(true);
      setFocusTick((value) => value + 1);
    }
    return valid;
  };

  const progressHandler = ({ loaded, total }: { loaded: number; total: number }) => {
    const step = Math.floor((loaded / Math.max(total, 1)) * 10);
    if (step === lastStep.current) return;
    lastStep.current = step;
    setPercent(step * 10);
  };

  const submit = async (next: boolean, flags: SubmitFlags = {}) => {
    if (busy) return;
    setAlert(null);
    setPrompt(null);
    if (!validate()) return;
    setSubmitting(true);
    lastStep.current = -1;
    setPercent(null);
    last.current = { next, flags };
    const controller = editing || !file ? new AbortController() : upload.start(file.size);
    abort.current = controller;
    const sendOptions = { signal: controller.signal, companyId: upload.companyId, onProgress: upload.staged ? undefined : progressHandler, onUpload: upload.onUpload };
    try {
      if (editing && current) {
        const changes = changedFields(current.type, initial, values, locked);
        if (Object.keys(changes).length === 0) {
          onClose();
          return;
        }
        await update.mutateAsync({ id: current.id, version: current.version, fields: changes, companyId: upload.companyId });
        notify.success(ATTACH_DIALOG_TEXTS.saved);
        onDone(current, false);
        return;
      }
      const identity = fileSha ?? `${file?.name}:${file?.size}:${file?.lastModified}`;
      const idempotencyKey = ring.keyFor(JSON.stringify([identity, type, values, links, flags, confirmUnverified]));
      if (replacing && current && file) {
        const saved = await replaceDocument(current.id, { file, capturedAt, idempotencyKey }, sendOptions);
        const changes = preview ? {} : changedFields(current.type, initial, values, locked);
        if (Object.keys(changes).length > 0) {
          try {
            await update.mutateAsync({ id: current.id, version: saved.version, fields: changes, companyId: upload.companyId });
          } catch (error) {
            notify.error(isApiError(error) ? error.message : "Não foi possível salvar os dados.");
          }
        }
        await refreshAfterDocumentChange(queryClient);
        notify.success(ATTACH_DIALOG_TEXTS.replaced);
        onDone(saved, false);
        return;
      }
      if (!file || !type) return;
      const created = await createDocument(
        {
          type,
          fields: xmlLocked ? {} : toApiFields(type, values, derived),
          links,
          file,
          capturedAt,
          confirmDuplicate: flags.confirmDuplicate,
          confirmUnverifiedSignature: needsUnverified && confirmUnverified,
          linkExisting: flags.linkExisting,
          upgradeExisting: flags.upgradeExisting,
          idempotencyKey,
        },
        sendOptions,
      );
      await refreshAfterDocumentChange(queryClient);
      notify.success(created.linked_existing ? ATTACH_DIALOG_TEXTS.linkedExisting : next ? ATTACH_DIALOG_TEXTS.attachedNext : ATTACH_DIALOG_TEXTS.attached);
      onDone(created, next);
    } catch (error) {
      if (upload.staged && !editing && upload.stopped(error)) return;
      if (error instanceof DOMException && error.name === "AbortError") {
        announce(ATTACH_DIALOG_TEXTS.cancelled);
        return;
      }
      fail(classifyAttachError(error));
    } finally {
      abort.current = null;
      setSubmitting(false);
      setPercent(null);
    }
  };

  const again = () => void submit(last.current.next, last.current.flags);
  useUploadComeback(view?.status === "interrupted", again, leaving || asking);

  const cancelUploading = async () => {
    await upload.cancel();
    if (mayBeStored(view)) void refreshAfterDocumentChange(queryClient);
  };

  const linkSame = async (hit: DuplicateHit) => {
    setSubmitting(true);
    try {
      await link.mutateAsync({ id: hit.document_id, links, companyId: upload.companyId });
      notify.success(ATTACH_DIALOG_TEXTS.linkedSame);
      onDone(null, false);
    } catch (error) {
      fail(classifyAttachError(error));
    } finally {
      setSubmitting(false);
    }
  };

  const cancel = () => {
    if (submitting && abort.current) {
      abort.current.abort();
      return;
    }
    onCancel();
  };

  const cannotSend = view !== null && !moving && view.action === null;
  const showData = type !== null;
  const dataVisible = dataOpen || (type !== null && OPEN_BY_DEFAULT.has(type)) || Object.values(errors).some(Boolean);
  const submitLabel = editing ? ATTACH_DIALOG_TEXTS.save : replacing ? ATTACH_DIALOG_TEXTS.replace : ATTACH_DIALOG_TEXTS.attach;
  const pendingLabel = editing ? ATTACH_DIALOG_TEXTS.saving : replacing ? ATTACH_DIALOG_TEXTS.replacing : ATTACH_DIALOG_TEXTS.attaching;
  const sharedCount = current && current.links_count > 1 ? current.links_count : 0;
  const canContinue = mode.kind === "attach" && existingCount + 1 < 10;

  return (
    <form
      ref={formRef}
      noValidate
      className="flex min-h-0 flex-1 flex-col gap-4 [@media(max-height:480px)]:min-h-fit [@media(max-height:480px)]:shrink-0"
      onSubmit={(event) => {
        event.preventDefault();
        void submit(false);
      }}
      onKeyDown={(event) => {
        if (event.key === "Enter" && event.target instanceof HTMLInputElement && event.target.type !== "file") event.preventDefault();
      }}
    >
      <div className="-mx-1 flex min-h-0 flex-1 flex-col gap-4 overflow-y-auto px-1 [@media(max-height:480px)]:min-h-fit [@media(max-height:480px)]:shrink-0 [@media(max-height:480px)]:overflow-visible">
      {alert ? (
        <Alert variant="destructive" role="alert">
          <CircleAlert aria-hidden="true" />
          <AlertDescription>{alert}</AlertDescription>
        </Alert>
      ) : null}
      {prompt?.kind === "duplicate" ? (
        <DuplicateNotice hits={prompt.hits} onLinkSame={(hit) => void linkSame(hit)} onAttachAnyway={() => void submit(false, { confirmDuplicate: true })} disabled={busy} />
      ) : prompt ? (
        <Alert variant="warning" role="alert">
          <CircleAlert aria-hidden="true" />
          <AlertDescription className="flex flex-col items-start gap-2">
            <p>{prompt.message}</p>
            {prompt.kind === "conflict" ? (
              <Button type="button" variant="outline" onClick={() => { void refreshAfterDocumentChange(queryClient); onClose(); }}>
                {ATTACH_DIALOG_TEXTS.refresh}
              </Button>
            ) : prompt.kind === "verified_xml_available" ? (
              <Button type="button" variant="outline" onClick={() => void submit(false, { upgradeExisting: true })}>
                {ATTACH_DIALOG_TEXTS.upgrade}
              </Button>
            ) : (
              <Button type="button" variant="outline" onClick={() => void submit(false, { linkExisting: true })}>
                {ATTACH_DIALOG_TEXTS.linkExisting}
              </Button>
            )}
          </AlertDescription>
        </Alert>
      ) : null}

      {!editing ? (
        <section aria-labelledby="doc-file" className="flex flex-col gap-2">
          <h3 id="doc-file" className="text-sm font-medium">{ATTACH_DIALOG_TEXTS.file}</h3>
          {view && file ? (
            <UploadFileRow
              as="div"
              name={file.name}
              kindLabel={kindLabelOf(file)}
              view={view}
              onRetry={again}
              onRestart={again}
              onCancel={cancelUploading}
              onAsking={setAsking}
              onRemove={() => {
                upload.reset();
                void chooseFile(null);
              }}
            />
          ) : (
            <FieldBox label="Arquivo" hideLabel error={fileError}>
              {(props) => (
                <FileInput
                  {...props}
                  aria-required={undefined}
                  autoFocus
                  value={fileError && !file ? { invalid: fileError } : file}
                  onChange={(value) => void chooseFile(value)}
                  accept={allowXml ? ACCEPT_ALL : ACCEPT_NO_XML}
                  maxBytes={MAX_BYTES}
                  messages={{ type: (allowXml ? FILE_MESSAGES : FILE_MESSAGES_NO_XML).type, tooLarge: FILE_MESSAGES.tooLarge, empty: FILE_MESSAGES.empty }}
                  disabled={busy}
                />
              )}
            </FieldBox>
          )}
          <p className="text-sm text-muted-foreground">
            {allowXml ? "PDF, JPG, PNG, HEIC ou XML da nota, até 20 MB" : "PDF, JPG, PNG ou HEIC, até 20 MB"}
            {". "}
            <a
              href={LICENSES_PATH}
              target="_blank"
              rel="noopener noreferrer"
              aria-label={`${HEIC_LICENSE_LINK_LABEL}, abre em nova aba`}
              className="underline underline-offset-4"
            >
              {HEIC_LICENSE_LINK_LABEL}
            </a>
          </p>
          {preparing || previewing ? (
            <p className="flex items-center gap-2 text-sm" role="status">
              <Spinner aria-hidden="true" role={undefined} aria-label={undefined} />
              {preparing ? ATTACH_DIALOG_TEXTS.preparing : ATTACH_DIALOG_TEXTS.reading}
            </p>
          ) : null}
          {preview ? (
            <p className="flex items-center gap-2 text-sm">
              {preview.signature === "valid" ? <ShieldCheck aria-hidden="true" className="size-4 text-success" /> : <ShieldAlert aria-hidden="true" className="size-4 text-warning" />}
              {preview.signature === "valid" ? ATTACH_DIALOG_TEXTS.signatureValid : ATTACH_DIALOG_TEXTS.unverifiedHelp}
            </p>
          ) : null}
          {preview && (preview.existing_document || preview.fiscal_note) ? (
            <Alert variant="info" role="status">
              <AlertDescription>{ATTACH_DIALOG_TEXTS.existingNote}</AlertDescription>
            </Alert>
          ) : null}
          {needsUnverified ? (
            <div className="flex flex-col gap-1">
              <Alert variant="warning" role="status">
                <ShieldAlert aria-hidden="true" />
                <AlertDescription>{ATTACH_DIALOG_TEXTS.unverified}</AlertDescription>
              </Alert>
              <div className="flex items-start gap-2">
                <Checkbox id="doc-unverified" disabled={frozen} aria-invalid={errors.unverified ? true : undefined} checked={confirmUnverified} onCheckedChange={(checked) => { setConfirmUnverified(checked === true); setErrors((old) => ({ ...old, unverified: "" })); }} className="mt-1" />
                <Label htmlFor="doc-unverified" className="text-sm">{ATTACH_DIALOG_TEXTS.unverifiedConfirm}</Label>
              </div>
              {errors.unverified ? <p role="alert" className="text-sm text-destructive">{errors.unverified}</p> : null}
            </div>
          ) : null}
        </section>
      ) : null}

      {editing && current ? (
        <p className="text-sm">
          <span className="font-medium wrap-anywhere">{displayName(current)}</span>
          {` · ${formatFileSize(current.current_version.size_bytes)}`}
        </p>
      ) : null}

      {replacing ? (
        <div className="flex flex-col gap-2">
          <p className="text-sm text-muted-foreground">{ATTACH_DIALOG_TEXTS.replaceNote}</p>
          {sharedCount > 0 ? <Alert variant="info"><AlertDescription>{ATTACH_DIALOG_TEXTS.replaceShared(sharedCount)}</AlertDescription></Alert> : null}
        </div>
      ) : null}

      {!mergedHits.length && hits.restricted === 0 ? null : !prompt ? (
        <DuplicateNotice hits={mergedHits} restrictedCount={hits.restricted} onLinkSame={(hit) => void linkSame(hit)} disabled={busy} />
      ) : null}

      <section aria-labelledby="doc-type" className="flex flex-col gap-2">
        <h3 id="doc-type" className="text-sm font-medium">{ATTACH_DIALOG_TEXTS.type}</h3>
        <FieldBox
          label="Tipo do documento"
          hideLabel
          error={errors.type || null}
          helper={xmlLocked ? ATTACH_DIALOG_TEXTS.typeFromFile : editing || replacing ? ATTACH_DIALOG_TEXTS.typeFixed : undefined}
        >
          {(props) => (
            <Select value={type ?? ""} onValueChange={changeType} disabled={frozen || xmlLocked || editing || replacing}>
              <SelectTrigger {...props} className="w-full max-md:h-11">
                <SelectValue placeholder="Escolha o tipo" />
              </SelectTrigger>
              <SelectContent position="popper" align="start">
                {typeOptions.map((each) => (
                  <SelectItem key={each} value={each}>{TYPE_LABELS[each]}</SelectItem>
                ))}
              </SelectContent>
            </Select>
          )}
        </FieldBox>
      </section>

      {showData ? (
        <Collapsible open={dataVisible} onOpenChange={setDataOpen} className="flex flex-col gap-2">
          <h3 className="text-sm font-medium">
            <CollapsibleTrigger asChild>
              <Button type="button" variant="ghost" className="group -ml-2.5">
                <ChevronRight aria-hidden="true" data-icon="inline-start" className="transition-transform group-data-[state=open]:rotate-90 motion-reduce:transition-none" />
                {ATTACH_DIALOG_TEXTS.data}
              </Button>
            </CollapsibleTrigger>
          </h3>
          <CollapsibleContent>
            <DocumentFields type={type} values={values} errors={errors} locked={locked} derived={derived} disabled={frozen} onChange={change} onBlurField={(name) => void blurField(name)} />
          </CollapsibleContent>
        </Collapsible>
      ) : null}

      {mode.kind === "attach" && link_kind && target.kind !== "card_bill_payment" ? (
        <Collapsible open={linkOpen} onOpenChange={setLinkOpen} className="flex flex-col gap-2">
          <h3 className="text-sm font-medium">
            <CollapsibleTrigger asChild>
              <Button type="button" variant="ghost" className="group -ml-2.5">
                <ChevronRight aria-hidden="true" data-icon="inline-start" className="transition-transform group-data-[state=open]:rotate-90 motion-reduce:transition-none" />
                {ATTACH_DIALOG_TEXTS.link}
              </Button>
            </CollapsibleTrigger>
          </h3>
          <p className="text-sm text-muted-foreground">
            {`Este documento fica ligado a: ${target.kind === "title" ? target.label : `Baixa de ${target.dateLabel}`} (${target.kind === "title" ? "esta conta" : "esta baixa"}). ${ATTACH_DIALOG_TEXTS.linkQuestion}`}
          </p>
          <CollapsibleContent>
            <DocumentTargetPicker
              kind={link_kind}
              selected={extra}
              originId={target.id}
              companyId={upload.companyId}
              disabled={frozen}
              onAdd={(choice) => setExtra((old) => [...old, choice])}
              onRemove={(choice) => setExtra((old) => old.filter((each) => !(each.id === choice.id && each.target === choice.target)))}
              onAnnounce={announce}
            />
          </CollapsibleContent>
        </Collapsible>
      ) : null}

      {percent !== null ? <p className="text-sm text-muted-foreground">{ATTACH_DIALOG_TEXTS.progress(percent)}</p> : null}
      <p role="status" className="sr-only">{polite}</p>
      {upload.staged ? <UploadQueueFooter uploads={view && file ? [{ key: "file", name: file.name, view }] : []} /> : null}
      </div>

      <DialogFooter className="max-sm:flex-row max-sm:flex-wrap max-sm:justify-end">
        {moving ? <p className="text-sm text-muted-foreground max-sm:w-full sm:mr-auto sm:self-center">{UPLOAD_TEXTS.waitToLeave}</p> : null}
        <Button type="button" variant="outline" disabled={moving} onClick={cancel} className="max-sm:flex-1">{CANCEL_LABEL}</Button>
        {canContinue ? (
          <PendingButton type="button" variant="outline" pending={submitting && clicked === "next"} pendingLabel={pendingLabel} disabled={busy || cannotSend} onClick={() => { setClicked("next"); void submit(true); }} className={`max-sm:order-first  max-sm:w-full ${file === null ? "max-sm:hidden" : ""}`}>
            {ATTACH_DIALOG_TEXTS.attachNext}
          </PendingButton>
        ) : null}
        <PendingButton type="submit" pending={submitting && clicked === "submit"} pendingLabel={pendingLabel} disabled={busy || cannotSend} onClick={() => setClicked("submit")} className="max-sm:flex-1">
          {submitLabel}
        </PendingButton>
      </DialogFooter>
    </form>
  );
}

export function AttachDocumentDialog({
  open,
  onOpenChange,
  target,
  description,
  preset,
  mode = { kind: "attach" },
  existingCount = 0,
  onAttached,
  onCloseAutoFocus,
}: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  target: AttachTarget;
  description?: string;
  preset?: AttachPreset;
  mode?: AttachMode;
  existingCount?: number;
  onAttached?: (document: FinanceDocument | null) => void;
  onCloseAutoFocus?: (event: Event) => void;
}) {
  const [round, setRound] = useState(0);
  const [guard, setGuard] = useState(false);
  const [keptText, setKeptText] = useState<string | null>(null);
  const leave = useRef<LeaveState>(CLEAN);
  const onLeaveState = useCallback((state: LeaveState) => {
    leave.current = state;
  }, []);

  const request = (next: boolean) => {
    if (next || leave.current.sending) return;
    if (leave.current.dirty) {
      setKeptText(leave.current.until);
      setGuard(true);
      return;
    }
    onOpenChange(false);
  };

  return (
    <>
      <Dialog open={open} onOpenChange={request}>
        <DialogContent
          className="flex max-h-dvh flex-col gap-4 max-sm:h-dvh max-sm:max-h-dvh max-sm:max-w-none max-sm:rounded-none sm:max-h-[90dvh] sm:max-w-2xl"
          onCloseAutoFocus={onCloseAutoFocus}
        >
          <DialogHeader>
            <DialogTitle className="wrap-anywhere">{titleOf(target, mode)}</DialogTitle>
            <DialogDescription className="wrap-anywhere">{description ?? (target.kind === "title" ? "Conta" : "Baixa")}</DialogDescription>
          </DialogHeader>
          {open ? (
            <Form
              key={round}
              target={target}
              mode={mode}
              preset={preset}
              existingCount={existingCount}
              leaving={guard}
              onLeaveState={onLeaveState}
              onClose={() => onOpenChange(false)}
              onCancel={() => request(false)}
              onDone={(document, next) => {
                leave.current = CLEAN;
                onAttached?.(document);
                if (next) setRound((value) => value + 1);
                else onOpenChange(false);
              }}
            />
          ) : null}
        </DialogContent>
      </Dialog>
      <ConfirmDialog
        open={guard}
        onOpenChange={setGuard}
        title={ATTACH_DIALOG_TEXTS.discardTitle}
        description={keptText ? `${ATTACH_DIALOG_TEXTS.discardBody} ${ATTACH_DIALOG_TEXTS.discardKept(keptText)}` : ATTACH_DIALOG_TEXTS.discardBody}
        confirmLabel={ATTACH_DIALOG_TEXTS.discard}
        cancelLabel={ATTACH_DIALOG_TEXTS.keep}
        onConfirm={() => {
          leave.current = CLEAN;
          setGuard(false);
          onOpenChange(false);
        }}
      />
    </>
  );
}
