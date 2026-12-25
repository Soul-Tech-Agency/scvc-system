"use client";

import { useQueryClient } from "@tanstack/react-query";
import { FileText, Info, Pencil, TriangleAlert, X } from "lucide-react";
import { useRouter } from "next/navigation";
import type { Node as PmNode } from "prosemirror-model";
import { Selection } from "prosemirror-state";
import { useEffect, useId, useMemo, useRef, useState, type ReactNode } from "react";

import { ActionsMenu, type MenuEntry } from "@/components/shared/actions-menu";
import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { DocumentTitle } from "@/components/shared/document-title";
import { PageBreadcrumb } from "@/components/shared/page-breadcrumb";
import { StatusBadge } from "@/components/shared/status-badge";
import {
  AlertDialog,
  AlertDialogAction,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
} from "@/components/ui/alert-dialog";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Separator } from "@/components/ui/separator";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { isApiError } from "@/lib/api/api-error";
import { notify } from "@/lib/notify";
import { useMediaQuery } from "@/lib/use-media-query";
import { cn } from "@/lib/utils";

import { fetchDocumentPreview } from "../../api/issued";
import { formsKeys } from "../../api/keys";
import { usePublishTemplate } from "../../api/templates";
import type {
  DataSource,
  DocumentCatalog,
  DocumentDefinition,
  DocumentLimits,
  FreeField,
  PartnerRole,
  PathMessage,
  SignatureLine,
  Template,
} from "../../api/types";
import { ChipCatalog, type PickerItem } from "../../lib/catalog";
import {
  insertPageBreak,
  markCommand,
  setAlign,
  setStyle,
  toggleList,
  toolbarState,
  type ToolbarState,
} from "../../lib/editor/commands";
import { bodyToDoc, chipsOf, countDoc, docToBody, pathToRange, plainChipCount } from "../../lib/editor/convert";
import { TEMPLATES_PATH } from "../../lib/paths";
import { TEXTS, thousands } from "../../lib/texts";
import { CopyTemplateDialog, DeleteTemplateDialog, DiscardDraftDialog, RenameTemplateDialog } from "../template-dialogs";
import { EditorToolbar, type ToolbarActions } from "../editor/editor-toolbar";
import { ProseEditor, type EditorSnapshot, type ProseEditorHandle } from "../editor/prose-editor";
import { VariablePicker } from "../editor/variable-picker";
import { DataSourcePanel } from "../panel/data-source-panel";
import { FreeFieldDialog, type FreeFieldDialogMode } from "../panel/free-field-dialog";
import { FREE_FIELDS_TEXTS, FreeFieldsPanel } from "../panel/free-fields-panel";
import { SignaturesPanel } from "../panel/signatures-panel";
import { PagesPreview } from "@/components/shared/pages-preview";
import { detailsOf, usePreviewQuery } from "../preview/use-preview-query";
import { newFreeFieldId } from "../../schemas/free-field";
import { PublishProblems, PROBLEMS_TEXTS, type Problem } from "./publish-problems";
import { useLeaveGuard } from "../use-leave-guard";
import { SaveStatus } from "./save-status";
import { useAutosave } from "./use-autosave";

export const EDITOR_TEXTS = {
  pageTitle: (name: string) => `Editor: ${name}`,
  draft: "Rascunho",
  draftOf: (n: number) => `Rascunho da v${n}`,
  rename: "Renomear modelo",
  moreActions: "Mais ações do modelo",
  copy: "Copiar modelo",
  discard: "Descartar rascunho",
  remove: "Excluir modelo",
  publish: "Publicar",
  publishing: "Publicando…",
  publishTitle: (n: number, name: string) => `Publicar a versão ${n} de ${name}?`,
  publishBody: "Depois de publicada, a versão não muda. Para alterar, você cria uma nova versão.",
  publishBodyNext: "Quem estiver emitindo este documento agora precisará conferir a prévia e emitir de novo.",
  published: "Modelo publicado.",
  panesPanel: "Dados e campos do modelo",
  panesText: "Texto do documento",
  panesPreview: "Prévia das páginas",
  tabPanel: "Dados e campos",
  tabText: "Texto",
  tabPreview: "Prévia",
  editorLabel: "Texto do documento",
  counter: (chars: number, maxChars: number, chips: number, maxChips: number) =>
    `${thousands(chars)} de ${thousands(maxChars)} caracteres · ${thousands(chips)} de ${thousands(maxChips)} variáveis`,
  charsLimit: (max: number) => `O texto pode ter no máximo ${thousands(max)} caracteres.`,
  chipsLimit: (max: number) => `O texto pode ter no máximo ${thousands(max)} variáveis.`,
  blocksLimit: (max: number) => `O texto pode ter no máximo ${thousands(max)} parágrafos.`,
  freeFieldsLimit: (max: number) => `O modelo pode ter no máximo ${max} campos livres.`,
  hint: "Digite [ ou use “Inserir variável” para colocar no texto um dado do sistema.",
  printNote: "A página impressa aparece na prévia.",
  pasteNotice: "Colado só com a formatação que o documento usa. Fontes, cores, imagens e tabelas ficaram de fora.",
  close: "Fechar",
  unprintable: "O texto tem caracteres que não podem ser impressos.",
  goToChar: "Ir ao caractere",
  saveInvalid: "Corrija os campos marcados para salvar o rascunho.",
  tooLong: "O documento passa de 10 páginas. Encurte o texto ou divida em dois modelos.",
  phoneNotice: "O construtor é mais confortável no computador. Você pode editar daqui, mas a página fica pequena.",
  archived: "Este modelo está arquivado. Reative-o para editar.",
  conflictTitle: "Este rascunho mudou",
  conflictBody:
    "Este rascunho foi alterado por outra pessoa. Recarregue para ver a versão atual. O que você mudou depois do último salvamento será perdido.",
  reload: "Recarregar",
  alt: (page: number, total: number, name: string) =>
    `Prévia da página ${page} de ${total} do modelo ${name}, com os nomes das variáveis entre colchetes`,
  freeFieldUpdated: "Campo livre atualizado.",
  leaveTitle: "Sair sem salvar?",
  leaveBody: "O que você mudou depois do último salvamento será perdido.",
  leaveStay: "Continuar editando",
  leave: "Sair",
};

type PickerTarget = { kind: "body"; trigger: number | null } | { kind: "line"; handle: ProseEditorHandle; trigger: number | null };

type Tab = "text" | "panel" | "preview";

function definitionOf(state: {
  dataSource: DataSource;
  partnerRole: PartnerRole | null;
  freeFields: FreeField[];
  signatures: { lines: SignatureLine[] } | null;
  doc: PmNode;
}): DocumentDefinition {
  return {
    format: 1,
    kind: "document",
    data_source: state.dataSource,
    partner_role: state.dataSource === "partner" ? (state.partnerRole ?? "partner") : state.dataSource === "purchase_contract" ? "seller" : state.dataSource === "sale_contract" ? "buyer" : null,
    free_fields: state.freeFields,
    body: docToBody(state.doc),
    signatures: state.signatures,
  };
}

function isBodyPath(path: string): boolean {
  return path === "body" || path.startsWith("body.");
}

export function DocumentWorkbench({
  template,
  definition,
  draftNumber,
  rowVersion,
  catalog,
  limits,
  grainMerchant,
  readOnly,
  onReload,
}: {
  template: Template;
  definition: DocumentDefinition;
  draftNumber: number;
  rowVersion: number;
  catalog: DocumentCatalog;
  limits: DocumentLimits;
  grainMerchant: boolean;
  readOnly: boolean;
  onReload: () => void;
}) {
  const router = useRouter();
  const queryClient = useQueryClient();
  const id = useId();
  const editorId = `${id}-editor`;
  const counterId = `${id}-counter`;
  const hintId = `${id}-hint`;
  const tooLongId = `${id}-too-long`;
  const wide = useMediaQuery("(min-width: 1440px)", true);
  const desktop = useMediaQuery("(min-width: 1024px)", true);
  const phone = useMediaQuery("(max-width: 767px)");

  const [initialDoc] = useState(() => bodyToDoc(definition.body));
  const doc = useRef<PmNode>(initialDoc);
  const [dataSource, setDataSource] = useState<DataSource>(definition.data_source);
  const [partnerRole, setPartnerRole] = useState<PartnerRole | null>(definition.partner_role);
  const [freeFields, setFreeFields] = useState<FreeField[]>(definition.free_fields);
  const [signatures, setSignatures] = useState<{ lines: SignatureLine[] } | null>(definition.signatures);
  const [latest, setLatest] = useState<DocumentDefinition>(definition);
  const [previewInput, setPreviewInput] = useState<DocumentDefinition>(definition);
  const previewTimer = useRef<ReturnType<typeof setTimeout> | null>(null);
  const [snapshot, setSnapshot] = useState<EditorSnapshot | null>(null);
  const [announcement, setAnnouncement] = useState("");
  const [pasteNotice, setPasteNotice] = useState(false);
  const [saveErrors, setSaveErrors] = useState<PathMessage[]>([]);
  const [problems, setProblems] = useState<PathMessage[] | null>(null);
  const [problemsFocus, setProblemsFocus] = useState(0);
  const [hadProblems, setHadProblems] = useState(false);
  const [publishOpen, setPublishOpen] = useState(false);
  const [picker, setPicker] = useState<PickerTarget | null>(null);
  const [freeFieldDialog, setFreeFieldDialog] = useState<{ mode: FreeFieldDialogMode; field: FreeField | null; target: PickerTarget | null } | null>(null);
  const [dialog, setDialog] = useState<"rename" | "copy" | "discard" | "delete" | null>(null);
  const [tab, setTab] = useState<Tab>("text");
  const [sideTab, setSideTab] = useState<"preview" | "panel">("preview");
  const [phoneNoticeOpen, setPhoneNoticeOpen] = useState(true);
  const [name, setName] = useState(template.name);
  const [failedOnce, setFailedOnce] = useState(false);
  const [conflict, setConflict] = useState(false);
  const editor = useRef<ProseEditorHandle>(null);
  const focusProblems = useRef(false);
  const toolbar = useRef<HTMLDivElement>(null);
  const focusedOnce = useRef(false);
  const createFreeFieldButton = useRef<HTMLButtonElement>(null);
  const signatureLabels = useRef(new Map<number, ProseEditorHandle | null>());

  const chips = useMemo(() => new ChipCatalog(catalog, dataSource, partnerRole, freeFields), [catalog, dataSource, partnerRole, freeFields]);

  const autosave = useAutosave({
    templateId: template.id,
    rowVersion,
    onSaved: (saved) => {
      setSaveErrors([]);
      queryClient.setQueryData(formsKeys.template(template.id), saved);
    },
    onInvalid: (details) => setSaveErrors(details),
  });

  if (autosave.state.kind === "failed" && !failedOnce) setFailedOnce(true);

  const leaveGuard = useLeaveGuard(
    () => (autosave.state.kind === "failed" ? "ask" : autosave.hasPending() || autosave.state.kind === "saving" ? "flush" : "leave"),
    () => autosave.flush(),
  );

  const preview = usePreviewQuery({
    scope: `builder:${template.id}`,
    input: previewInput,
    latest,
    fetcher: (input, signal) => fetchDocumentPreview(input, signal),
  });

  useEffect(() => {
    const warn = (event: BeforeUnloadEvent) => {
      if (autosave.state.kind === "failed" || autosave.hasPending()) event.preventDefault();
    };
    const hide = () => {
      if (document.visibilityState === "hidden") void autosave.flush();
    };
    window.addEventListener("beforeunload", warn);
    document.addEventListener("visibilitychange", hide);
    return () => {
      window.removeEventListener("beforeunload", warn);
      document.removeEventListener("visibilitychange", hide);
    };
  }, [autosave]);

  useEffect(
    () => () => {
      if (previewTimer.current) clearTimeout(previewTimer.current);
    },
    [],
  );

  const changed = (next: Partial<{ dataSource: DataSource; partnerRole: PartnerRole | null; freeFields: FreeField[]; signatures: { lines: SignatureLine[] } | null }>) => {
    if (readOnly) return;
    const value = definitionOf({
      dataSource: next.dataSource ?? dataSource,
      partnerRole: next.partnerRole !== undefined ? next.partnerRole : partnerRole,
      freeFields: next.freeFields ?? freeFields,
      signatures: next.signatures !== undefined ? next.signatures : signatures,
      doc: doc.current,
    });
    setLatest(value);
    autosave.schedule(value);
    if (previewTimer.current) clearTimeout(previewTimer.current);
    previewTimer.current = setTimeout(() => setPreviewInput(value), 400);
  };

  const counts = countDoc(doc.current);
  const signatureChips = (signatures?.lines ?? []).reduce((sum, line) => sum + plainChipCount(line.label) + plainChipCount(line.caption), 0);
  const totalChips = counts.chips + signatureChips;
  const charsOver = counts.chars > limits.chars;
  const chipsOver = totalChips > limits.chips;
  const blocksOver = counts.blocks > limits.body_blocks;
  const nearLimit = counts.chars >= limits.chars * 0.9 || totalChips >= limits.chips * 0.9;

  const bodyChips = chipsOf(doc.current);
  const signatureRefs = (signatures?.lines ?? []).flatMap((line) => [...line.label, ...line.caption]);
  const usage: Record<string, number> = {};
  for (const chip of bodyChips) if (chip.type === "free_field") usage[chip.value] = (usage[chip.value] ?? 0) + 1;
  for (const inline of signatureRefs) if (inline.type === "free_field") usage[inline.id] = (usage[inline.id] ?? 0) + 1;
  const notOfferedBody = bodyChips.filter((chip) => chip.type === "variable" && !chips.isOffered(chip.value));
  const notOffered = notOfferedBody.length + signatureRefs.filter((inline) => inline.type === "variable" && !chips.isOffered(inline.key)).length;

  const previewDetails = detailsOf(preview.error);
  const fieldErrors = [...saveErrors, ...previewDetails, ...(problems ?? [])];
  const unprintable = fieldErrors.find((detail) => detail.offset !== undefined && isBodyPath(detail.path));
  const highlight = unprintable ? pathToRange(doc.current, unprintable.path, unprintable.offset) : null;
  const bodyMessages = [...new Set(fieldErrors.filter((detail) => detail.path === "body").map((detail) => detail.message))].filter(
    (message) => message !== EDITOR_TEXTS.tooLong,
  );
  const signatureErrors: Record<string, string> = {};
  for (const detail of fieldErrors) if (detail.path.startsWith("signatures.")) signatureErrors[detail.path] = detail.message;

  const tooLong = preview.data?.too_long ?? false;

  const announce = (text: string) => {
    setAnnouncement("");
    window.setTimeout(() => setAnnouncement(text), 50);
  };

  const showTab = (target: "text" | "panel" | "preview") => {
    if (wide) return;
    if (desktop) {
      if (target !== "text") setSideTab(target);
      return;
    }
    setTab(target);
  };

  const focusBodyRange = (range: { from: number; to: number } | null) => {
    showTab("text");
    window.setTimeout(() => {
      if (range) editor.current?.select(range.from, range.to);
      else editor.current?.focus();
    }, 0);
  };

  const run = (command: Parameters<ProseEditorHandle["run"]>[0]) => editor.current?.run(command);

  const actions: ToolbarActions = {
    setStyle: (style) => run(setStyle(style)),
    toggleMark: (mark) => run(markCommand(mark)),
    setAlign: (align) => run(setAlign(align)),
    toggleList: (style) => run(toggleList(style)),
    pageBreak: () => run(insertPageBreak),
    undo: () => editor.current?.undo(),
    redo: () => editor.current?.redo(),
    insertVariable: () => setPicker({ kind: "body", trigger: null }),
    backToText: () => editor.current?.focus(),
  };

  const insertInto = (target: PickerTarget, type: "variable" | "free_field", value: string) => {
    if (target.kind === "line") {
      target.handle.insertChip(type, value, target.trigger);
      return;
    }
    if (!focusedOnce.current) run((state, dispatch) => {
      dispatch?.(state.tr.setSelection(Selection.atEnd(state.doc)));
      return true;
    });
    editor.current?.insertChip(type, value, target.trigger);
  };

  const choose = (item: PickerItem) => {
    const target = picker;
    setPicker(null);
    if (target) window.setTimeout(() => insertInto(target, item.kind, item.value), 0);
  };

  const problemList: Problem[] = (problems ?? []).map((detail, index) => {
    const key = `${detail.path}-${index}`;
    if (detail.path === "body" && detail.message === EDITOR_TEXTS.tooLong) {
      return { key, text: `Documento: ${detail.message}`, onSelect: () => { showTab("preview"); window.setTimeout(() => document.getElementById(tooLongId)?.focus(), 0); } };
    }
    if (isBodyPath(detail.path)) {
      const range = detail.path === "body" ? null : pathToRange(doc.current, detail.path, detail.offset);
      let text = `Texto: ${detail.message}`;
      if (range?.kind === "chip") {
        const node = doc.current.nodeAt(range.from);
        if (node) {
          const type = node.type.name === "variable" ? "variable" : "free_field";
          const info = chips.chip(type, (node.attrs.key ?? node.attrs.id) as string);
          const label = type === "variable" ? info.text : info.text.split(" › ").slice(1).join(" › ");
          text = type === "variable" ? `Texto, variável ${label}: ${detail.message}` : `Texto, campo livre ${label}: ${detail.message}`;
        }
      }
      return { key, text, onSelect: () => focusBodyRange(range) };
    }
    const signature = /^signatures\.lines\.(\d+)/.exec(detail.path);
    if (signature) {
      const line = Number(signature[1]);
      return {
        key,
        text: `Assinaturas, linha ${line + 1}: ${detail.message}`,
        onSelect: () => {
          showTab("panel");
          window.setTimeout(() => signatureLabels.current.get(line)?.focus(), 0);
        },
      };
    }
    if (detail.path.startsWith("free_fields")) {
      return { key, text: `${FREE_FIELDS_TEXTS.heading}: ${detail.message}`, onSelect: () => { showTab("panel"); window.setTimeout(() => createFreeFieldButton.current?.focus(), 0); } };
    }
    if (detail.path.startsWith("signatures")) {
      return { key, text: `Assinaturas: ${detail.message}`, onSelect: () => showTab("panel") };
    }
    return { key, text: detail.message, onSelect: () => showTab("panel") };
  });

  const publishMutation = usePublishTemplate(template.id);

  const startPublish = async () => {
    if (tooLong) {
      showTab("preview");
      window.setTimeout(() => document.getElementById(tooLongId)?.focus(), 0);
      return;
    }
    const saved = await autosave.flush();
    if (saved) setPublishOpen(true);
  };

  const confirmPublish = async () => {
    try {
      await publishMutation.mutateAsync(autosave.rowVersion());
      notify.success(EDITOR_TEXTS.published);
      router.push(`${TEMPLATES_PATH}?publicado=${encodeURIComponent(template.id)}`);
    } catch (error) {
      if (isApiError(error) && error.status === 422) {
        const details = detailsOf(error);
        setProblems(details.length > 0 ? details : [{ path: "body", message: error.message }]);
        setHadProblems(true);
        focusProblems.current = true;
        return;
      }
      if (isApiError(error) && error.status === 409) {
        autosave.reset(autosave.rowVersion());
        setConflict(true);
        return;
      }
      throw error;
    }
  };

  const showConflict = conflict || autosave.state.kind === "conflict";

  const problemsResolved = hadProblems && problems !== null && problems.length === 0;

  const counter = (
    <div id={counterId} className={cn("flex items-center gap-1 text-sm text-muted-foreground tabular-nums", nearLimit && "font-semibold text-foreground", (charsOver || chipsOver) && "text-destructive")}>
      {nearLimit || charsOver || chipsOver ? <TriangleAlert aria-hidden="true" className="size-4" /> : null}
      {EDITOR_TEXTS.counter(counts.chars, limits.chars, totalChips, limits.chips)}
    </div>
  );

  const textPane = (
    <div className="flex min-h-0 flex-col gap-2">
      <EditorToolbar
        ref={toolbar}
        state={snapshot ? toolbarState(snapshot.state) : ({ marks: [], style: "paragraph", align: "justify", list: null } as ToolbarState)}
        canUndo={snapshot?.canUndo ?? false}
        canRedo={snapshot?.canRedo ?? false}
        actions={actions}
        controls={editorId}
        phone={phone}
        disabled={readOnly}
      />
      <p className="text-xs text-muted-foreground">{EDITOR_TEXTS.printNote}</p>
      {pasteNotice ? (
        <p role="status" className="flex items-center gap-2 text-sm">
          <Info aria-hidden="true" className="size-4 shrink-0" />
          {EDITOR_TEXTS.pasteNotice}
          <Button type="button" variant="ghost" size="sm" onClick={() => setPasteNotice(false)} aria-label={EDITOR_TEXTS.close}>
            <X aria-hidden="true" />
          </Button>
        </p>
      ) : null}
      <VariablePicker
        open={picker !== null}
        onOpenChange={(open) => !open && setPicker(null)}
        onClosed={() => {
          if (picker?.kind === "line") picker.handle.focus();
          else editor.current?.focus();
        }}
        groups={chips.pickerGroups()}
        limitReason={totalChips >= limits.chips ? EDITOR_TEXTS.chipsLimit(limits.chips) : null}
        freeFieldReason={freeFields.length >= limits.free_fields ? EDITOR_TEXTS.freeFieldsLimit(limits.free_fields) : null}
        showNoSourceHint={dataSource === "none"}
        phone={phone}
        onChoose={choose}
        onNewFreeField={() => {
          const target = picker;
          setPicker(null);
          setFreeFieldDialog({ mode: "create-insert", field: null, target });
        }}
        anchor={
          <div
            className="min-h-64 rounded-md border bg-background p-4 focus-within:ring-2 focus-within:ring-ring"
            onFocus={() => {
              focusedOnce.current = true;
            }}
          >
            <ProseEditor
              ref={editor}
              variant="document"
              id={editorId}
              initialDoc={initialDoc}
              chips={chips}
              readOnly={readOnly}
              highlight={highlight ? { from: highlight.from, to: highlight.to } : null}
              ariaLabel={EDITOR_TEXTS.editorLabel}
              ariaDescribedBy={counts.chips === 0 ? `${counterId} ${hintId}` : counterId}
              onChange={(next) => {
                doc.current = next;
                setPasteNotice(false);
                changed({});
              }}
              onSnapshot={setSnapshot}
              onTrigger={(pos) => setPicker({ kind: "body", trigger: pos })}
              onPasteNotice={() => setPasteNotice(true)}
              onToolbar={() => toolbar.current?.querySelector<HTMLElement>("button, [role=combobox]")?.focus()}
              onAnnounce={announce}
              className="min-h-56"
            />
          </div>
        }
      />
      {counter}
      {charsOver ? <p className="text-sm text-destructive">{EDITOR_TEXTS.charsLimit(limits.chars)}</p> : null}
      {chipsOver ? <p className="text-sm text-destructive">{EDITOR_TEXTS.chipsLimit(limits.chips)}</p> : null}
      {blocksOver ? <p className="text-sm text-destructive">{EDITOR_TEXTS.blocksLimit(limits.body_blocks)}</p> : null}
      {bodyMessages
        .filter((message) => ![EDITOR_TEXTS.charsLimit(limits.chars), EDITOR_TEXTS.chipsLimit(limits.chips), EDITOR_TEXTS.blocksLimit(limits.body_blocks)].includes(message))
        .map((message) => (
          <p key={message} className="text-sm text-destructive">
            {message}
          </p>
        ))}
      {counts.chips === 0 ? (
        <p id={hintId} className="text-sm text-muted-foreground">
          {EDITOR_TEXTS.hint}
        </p>
      ) : null}
      {unprintable && highlight ? (
        <Alert variant="destructive" role="alert">
          <TriangleAlert aria-hidden="true" />
          <AlertDescription className="flex flex-col items-start gap-2">
            {EDITOR_TEXTS.unprintable}
            <Button type="button" variant="outline" size="sm" onClick={() => focusBodyRange(highlight)}>
              {EDITOR_TEXTS.goToChar}
            </Button>
          </AlertDescription>
        </Alert>
      ) : null}
    </div>
  );

  const panelPane = (
    <div className="flex flex-col gap-4">
      <DataSourcePanel
        dataSource={dataSource}
        partnerRole={partnerRole}
        grainMerchant={grainMerchant}
        notOffered={notOffered}
        disabled={readOnly}
        onChange={(source, role) => {
          const before = notOffered;
          setDataSource(source);
          setPartnerRole(role);
          changed({ dataSource: source, partnerRole: role });
          const after = new ChipCatalog(catalog, source, role, freeFields);
          const count =
            bodyChips.filter((chip) => chip.type === "variable" && !after.isOffered(chip.value)).length +
            signatureRefs.filter((inline) => inline.type === "variable" && !after.isOffered(inline.key)).length;
          if (count > 0 && count !== before) announce(count === 1 ? "1 variável não existe para os dados escolhidos." : `${count} variáveis não existem para os dados escolhidos.`);
        }}
        onGoToFirst={() => {
          const first = notOfferedBody[0];
          if (first) focusBodyRange({ from: first.pos, to: first.pos + 1 });
        }}
      />
      <Separator />
      <FreeFieldsPanel
        freeFields={freeFields}
        usage={usage}
        max={limits.free_fields}
        disabled={readOnly}
        createRef={createFreeFieldButton}
        onCreate={() => setFreeFieldDialog({ mode: "create", field: null, target: null })}
        onEdit={(field) => setFreeFieldDialog({ mode: "edit", field, target: null })}
        onInsert={(field) => insertInto({ kind: "body", trigger: null }, "free_field", field.id)}
        onRemove={(field) => {
          const next = freeFields.filter((each) => each.id !== field.id);
          setFreeFields(next);
          changed({ freeFields: next });
          announce(FREE_FIELDS_TEXTS.removed);
          window.setTimeout(() => createFreeFieldButton.current?.focus(), 0);
        }}
      />
      <Separator />
      <SignaturesPanel
        signatures={signatures}
        limits={limits}
        chips={chips}
        errors={signatureErrors}
        showRequired={problems !== null}
        disabled={readOnly}
        firstLabelRef={signatureLabels}
        onChange={(next) => {
          setSignatures(next);
          changed({ signatures: next });
        }}
        onPick={(handle, trigger) => setPicker({ kind: "line", handle, trigger })}
      />
    </div>
  );

  const previewPane = (
    <PagesPreview
      pages={preview.data?.pages ?? null}
      pageCount={preview.data?.page_count ?? null}
      tooLong={tooLong}
      tooLongMessage={EDITOR_TEXTS.tooLong}
      tooLongId={tooLongId}
      status={preview.status}
      notice={preview.notice}
      onRefresh={preview.refresh}
      altFor={(page, total) => EDITOR_TEXTS.alt(page, total, name)}
    />
  );

  const publishButton = (
    <Button
      type="button"
      onClick={() => void startPublish()}
      aria-disabled={tooLong || readOnly || undefined}
      aria-describedby={tooLong ? tooLongId : undefined}
      disabled={readOnly}
      className="max-md:h-11 max-md:flex-1"
    >
      {EDITOR_TEXTS.publish}
    </Button>
  );

  const neverPublished = template.published_version === null;
  const menuEntries: MenuEntry[] = [
    { kind: "action", label: EDITOR_TEXTS.rename, onSelect: () => setDialog("rename") },
    { kind: "action", label: EDITOR_TEXTS.copy, onSelect: () => setDialog("copy") },
    neverPublished
      ? { kind: "destructive", label: EDITOR_TEXTS.remove, onSelect: () => setDialog("delete") }
      : { kind: "action", label: EDITOR_TEXTS.discard, onSelect: () => setDialog("discard") },
  ];

  const saveStatus = <SaveStatus state={autosave.state} onRetry={() => void autosave.flush()} savedAfterFailure={failedOnce} />;

  const section = (labelId: string, title: string, content: ReactNode, className?: string) => (
    <section aria-labelledby={labelId} className={cn("flex min-h-0 min-w-0 flex-col gap-3 overflow-auto p-3", className)}>
      <h2 id={labelId} className={cn("text-lg font-semibold", !wide && "sr-only")}>
        {title}
      </h2>
      {content}
    </section>
  );

  return (
    <div className="flex min-w-0 flex-col gap-3">
      <DocumentTitle title={EDITOR_TEXTS.pageTitle(name)} />
      <PageBreadcrumb trail={[{ label: TEXTS.areaGroup }, { label: TEXTS.templates, href: TEMPLATES_PATH }]} current={name} />
      <div role="toolbar" aria-label="Ferramentas do modelo" className="flex flex-wrap items-center gap-2">
        <h1 className="text-xl font-semibold wrap-anywhere">{name}</h1>
        <Button type="button" variant="ghost" size="icon" className="size-8 max-md:size-11" aria-label={EDITOR_TEXTS.rename} disabled={readOnly} onClick={() => setDialog("rename")}>
          <Pencil aria-hidden="true" />
        </Button>
        <StatusBadge variant="outline" icon={FileText} label={TEXTS.documentBadge} />
        <StatusBadge
          variant={neverPublished ? "outline" : "info"}
          icon={Pencil}
          label={neverPublished ? EDITOR_TEXTS.draft : EDITOR_TEXTS.draftOf(draftNumber)}
        />
        {phone ? null : saveStatus}
        <span className="ml-auto flex items-center gap-2">
          <ActionsMenu label={EDITOR_TEXTS.moreActions} entries={readOnly ? [] : menuEntries} />
          {phone ? null : publishButton}
        </span>
      </div>
      {readOnly ? (
        <Alert variant="info">
          <Info aria-hidden="true" />
          <AlertDescription>{EDITOR_TEXTS.archived}</AlertDescription>
        </Alert>
      ) : null}
      {phone && phoneNoticeOpen ? (
        <Alert variant="info">
          <Info aria-hidden="true" />
          <AlertDescription className="flex items-start justify-between gap-2">
            {EDITOR_TEXTS.phoneNotice}
            <Button type="button" variant="ghost" size="icon" className="size-11" aria-label={EDITOR_TEXTS.close} onClick={() => setPhoneNoticeOpen(false)}>
              <X aria-hidden="true" />
            </Button>
          </AlertDescription>
        </Alert>
      ) : null}
      {autosave.state.kind === "failed" && autosave.state.invalid ? (
        <Alert variant="destructive" role="alert">
          <TriangleAlert aria-hidden="true" />
          <AlertDescription>{EDITOR_TEXTS.saveInvalid}</AlertDescription>
        </Alert>
      ) : null}
      {problems !== null && problems.length > 0 ? (
        <PublishProblems problems={problemList} focusKey={problemsFocus} onClose={() => setProblems(null)} />
      ) : null}
      <p className="sr-only" role="status">
        {problemsResolved ? PROBLEMS_TEXTS.allFixed : announcement}
      </p>
      {wide ? (
        <main className="grid min-h-[70vh] grid-cols-[320px_minmax(520px,1fr)_minmax(0,1fr)] divide-x rounded-md border">
          {section(`${id}-panel`, EDITOR_TEXTS.panesPanel, panelPane)}
          {section(`${id}-text`, EDITOR_TEXTS.panesText, textPane)}
          {section(`${id}-preview`, EDITOR_TEXTS.panesPreview, previewPane)}
        </main>
      ) : desktop ? (
        <main className="grid min-h-[70vh] grid-cols-2 divide-x rounded-md border">
          {section(`${id}-text`, EDITOR_TEXTS.panesText, textPane)}
          <Tabs value={sideTab} onValueChange={(value) => setSideTab(value as "preview" | "panel")} className="min-w-0 p-3">
            <TabsList>
              <TabsTrigger value="preview">{EDITOR_TEXTS.tabPreview}</TabsTrigger>
              <TabsTrigger value="panel">{EDITOR_TEXTS.tabPanel}</TabsTrigger>
            </TabsList>
            <TabsContent value="preview" forceMount className="data-[state=inactive]:hidden">
              {section(`${id}-preview`, EDITOR_TEXTS.panesPreview, previewPane, "p-0")}
            </TabsContent>
            <TabsContent value="panel" forceMount className="data-[state=inactive]:hidden">
              {section(`${id}-panel`, EDITOR_TEXTS.panesPanel, panelPane, "p-0")}
            </TabsContent>
          </Tabs>
        </main>
      ) : (
        <main className={cn("min-w-0", phone && "pb-24")}>
          <Tabs value={tab} onValueChange={(value) => setTab(value as Tab)}>
            <TabsList className="w-full">
              <TabsTrigger value="text" className="max-md:h-11">{EDITOR_TEXTS.tabText}</TabsTrigger>
              <TabsTrigger value="panel" className="max-md:h-11">{EDITOR_TEXTS.tabPanel}</TabsTrigger>
              <TabsTrigger value="preview" className="max-md:h-11">{EDITOR_TEXTS.tabPreview}</TabsTrigger>
            </TabsList>
            <TabsContent value="text" forceMount className="data-[state=inactive]:hidden">
              {section(`${id}-text`, EDITOR_TEXTS.panesText, textPane, "px-0")}
            </TabsContent>
            <TabsContent value="panel" forceMount className="data-[state=inactive]:hidden">
              {section(`${id}-panel`, EDITOR_TEXTS.panesPanel, panelPane, "px-0")}
            </TabsContent>
            <TabsContent value="preview" forceMount className="data-[state=inactive]:hidden">
              {section(`${id}-preview`, EDITOR_TEXTS.panesPreview, previewPane, "px-0")}
            </TabsContent>
          </Tabs>
        </main>
      )}
      {phone ? (
        <div data-bottom-actions className="fixed inset-x-0 bottom-0 z-20 flex items-center gap-3 border-t bg-background p-3 pb-[max(0.75rem,env(safe-area-inset-bottom))]">
          {saveStatus}
          {publishButton}
        </div>
      ) : null}
      {freeFieldDialog ? (
        <FreeFieldDialog
          open
          onOpenChange={(open) => !open && setFreeFieldDialog(null)}
          field={freeFieldDialog.field}
          mode={freeFieldDialog.mode}
          limits={limits}
          freeFields={freeFields}
          newId={() => newFreeFieldId(freeFields.map((field) => field.id))}
          onSave={(field) => {
            const exists = freeFields.some((each) => each.id === field.id);
            const next = exists ? freeFields.map((each) => (each.id === field.id ? field : each)) : [...freeFields, field];
            setFreeFields(next);
            changed({ freeFields: next });
            if (exists) announce(EDITOR_TEXTS.freeFieldUpdated);
            const target = freeFieldDialog.target;
            if (freeFieldDialog.mode === "create-insert") window.setTimeout(() => insertInto(target ?? { kind: "body", trigger: null }, "free_field", field.id), 0);
          }}
        />
      ) : null}
      <ConfirmDialog
        open={publishOpen}
        onOpenChange={setPublishOpen}
        variant="default"
        title={EDITOR_TEXTS.publishTitle(draftNumber, name)}
        description={
          <>
            <span className="block">{EDITOR_TEXTS.publishBody}</span>
            {draftNumber > 1 ? <span className="mt-2 block">{EDITOR_TEXTS.publishBodyNext}</span> : null}
          </>
        }
        confirmLabel={EDITOR_TEXTS.publish}
        pendingLabel={EDITOR_TEXTS.publishing}
        onConfirm={confirmPublish}
        onCloseAutoFocus={(event) => {
          if (!focusProblems.current) return;
          focusProblems.current = false;
          event.preventDefault();
          setProblemsFocus((value) => value + 1);
        }}
      />
      <ConfirmDialog
        open={leaveGuard.open}
        onOpenChange={(open) => !open && leaveGuard.cancel()}
        variant="default"
        title={EDITOR_TEXTS.leaveTitle}
        description={EDITOR_TEXTS.leaveBody}
        cancelLabel={EDITOR_TEXTS.leaveStay}
        confirmLabel={EDITOR_TEXTS.leave}
        onConfirm={leaveGuard.leave}
      />
      <AlertDialog open={showConflict}>
        <AlertDialogContent onEscapeKeyDown={(event) => event.preventDefault()}>
          <AlertDialogHeader>
            <AlertDialogTitle>{EDITOR_TEXTS.conflictTitle}</AlertDialogTitle>
            <AlertDialogDescription>{EDITOR_TEXTS.conflictBody}</AlertDialogDescription>
          </AlertDialogHeader>
          <AlertDialogFooter>
            <AlertDialogAction onClick={onReload}>{EDITOR_TEXTS.reload}</AlertDialogAction>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>
      <RenameTemplateDialog
        open={dialog === "rename"}
        onOpenChange={(open) => !open && setDialog(null)}
        template={{ id: template.id, name }}
        onRenamed={(renamed) => setName(renamed.name)}
      />
      <CopyTemplateDialog open={dialog === "copy"} onOpenChange={(open) => !open && setDialog(null)} template={{ id: template.id, name }} />
      <DiscardDraftDialog
        open={dialog === "discard"}
        onOpenChange={(open) => !open && setDialog(null)}
        template={template}
        draftNumber={draftNumber}
        onDone={onReload}
      />
      <DeleteTemplateDialog
        open={dialog === "delete"}
        onOpenChange={(open) => !open && setDialog(null)}
        template={{ id: template.id, name }}
        onDone={() => router.push(TEMPLATES_PATH)}
      />
    </div>
  );
}
