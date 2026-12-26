"use client";

import { useQuery, useQueryClient } from "@tanstack/react-query";
import { Eye, FileText, Info, Pencil, Plus, SlidersHorizontal, Table2, TriangleAlert, X } from "lucide-react";
import { useRouter } from "next/navigation";
import type { Node as PmNode } from "prosemirror-model";
import { Selection, type Command } from "prosemirror-state";
import { ToggleGroup } from "radix-ui";
import { useEffect, useId, useMemo, useRef, useState, type ReactNode, type RefObject } from "react";

import { ActionsMenu, type MenuEntry } from "@/components/shared/actions-menu";
import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { DocumentTitle } from "@/components/shared/document-title";
import { PageBreadcrumb } from "@/components/shared/page-breadcrumb";
import { PageHeader } from "@/components/shared/page-header";
import { StatusBadge } from "@/components/shared/status-badge";
import {
  AlertDialog,
  AlertDialogAction,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
} from "@/components/ui/alert-dialog";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import { Separator } from "@/components/ui/separator";
import { Sheet, SheetContent, SheetDescription, SheetHeader, SheetTitle } from "@/components/ui/sheet";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { companyLogoQueryOptions } from "@/features/party/api/company-logo";
import { useActiveCompany, useCan } from "@/lib/account/active-company-context";
import { isApiError } from "@/lib/api/api-error";
import { notify } from "@/lib/notify";
import { useMediaQuery } from "@/lib/use-media-query";
import { useReturnFocus } from "@/lib/use-return-focus";
import { cn } from "@/lib/utils";

import type { ImagePurpose, TemplateImage } from "../../api/images";
import { fetchDocumentPreview } from "../../api/issued";
import { formsKeys } from "../../api/keys";
import { convertDefinition, fetchTemplate, usePublishTemplate } from "../../api/templates";
import type {
  DataSource,
  DocumentCatalog,
  DesignedLimits,
  DocumentDefinition,
  DocumentLimits,
  FreeField,
  PartnerRole,
  PathMessage,
  SignatureLine,
  TableLook,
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
import { bodyToDoc, chipsOf, countDoc, docToBody, isDocEmpty, pathToRange, plainChipCount } from "../../lib/editor/convert";
import { PRESETS, designFields, designFrom, designOf, isAdjusted, newFooter, newHeader, type Design } from "../../lib/design";
import { imageAt, imageIds, insertImage, moveSelectedBlock, removeSelectedBlock, setImage } from "../../lib/editor/fixed-blocks";
import { pageMarks, type PageLook } from "../../lib/editor/page-look";
import { SUMMARY_SOURCES, summaryTable } from "../../lib/editor/summary-table";
import {
  PRESET_TABLE_LOOKS,
  addColumn,
  addProblems,
  addRow,
  cellCount,
  emptyTable,
  insertTable,
  moveTable,
  removeColumn,
  removeRow,
  removeTable,
  setColumn,
  setTable,
  sizeProblem,
  tableAt,
  tablesOf,
} from "../../lib/editor/tables";
import { TEMPLATES_PATH } from "../../lib/paths";
import { TEXTS, thousands } from "../../lib/texts";
import { AskClaudePopover, AssistantMarkAlert, CLAUDE_TEXTS } from "../assistant/ask-claude";
import { CopyTemplateDialog, DeleteTemplateDialog, DiscardDraftDialog, RenameTemplateDialog } from "../template-dialogs";
import { EditorToolbar, TOOLBAR_TEXTS, type ToolbarActions } from "../editor/editor-toolbar";
import { IMAGE_TEXTS, ProseEditor, type EditorSnapshot, type ProseEditorHandle } from "../editor/prose-editor";
import { VariablePicker } from "../editor/variable-picker";
import { DataSourcePanel } from "../panel/data-source-panel";
import { FreeFieldDialog, type FreeFieldDialogMode } from "../panel/free-field-dialog";
import { FREE_FIELDS_TEXTS, FreeFieldsPanel } from "../panel/free-fields-panel";
import { SignaturesPanel } from "../panel/signatures-panel";
import { FooterCard } from "../page/footer-card";
import { HeaderCard } from "../page/header-card";
import { ImageCard } from "../page/image-card";
import { ImageLibraryDialog, type LibraryTab } from "../page/image-library-dialog";
import { PageSurface, type SurfacePart, type SurfaceZoom } from "../page/page-surface";
import { InsertTableDialog } from "../page/insert-table-dialog";
import { StylePanel } from "../page/style-panel";
import { TableCard, type CardAction } from "../page/table-card";
import { useEditorImages } from "../page/use-editor-images";
import { PAGES_PREVIEW_TEXTS, PagesPreview, pagesText } from "@/components/shared/pages-preview";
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
  archived: TEXTS.archivedForEdit,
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
  region: "Página do documento",
  panel: "Ajustes do documento",
  tabStyle: "Estilo",
  settings: "Ajustes",
  settingsHelp: "Estilo, cabeçalho, rodapé, dados e campos do modelo.",
  seePrint: "Ver como imprime",
  backToEdit: "Voltar a editar",
  printLine: "Estas são as páginas como vão sair no PDF.",
  editFirst: "Volte a editar para mudar o texto.",
  tapToWrite: "Toque em 100% para escrever.",
  insert: "Inserir",
  insertHeader: "Cabeçalho",
  insertFooter: "Rodapé",
  insertSignatures: "Assinaturas",
  headerSelected: "Cabeçalho selecionado.",
  footerSelected: "Rodapé selecionado.",
  stillValid: (n: number) => `A versão ${n} continua valendo até você publicar este rascunho.`,
  convertTitle: "Usar o novo visual?",
  convertBody: "Este modelo vai usar o novo visual. As versões já publicadas e os documentos emitidos não mudam.",
  convertConfirm: "Continuar",
  converting: "Mudando…",
  converted: "Modelo no novo visual.",
  convertFailed: "Não foi possível usar o novo visual. Tente de novo.",
  undo: "Desfazer",
  seeMyText: "Ver meu texto",
  detached: "Suas mudanças não estão sendo salvas. Copie o que precisar e recarregue.",
  forbidden: "Você não pode mais mudar modelos. Suas mudanças não foram salvas. Peça a um dono da companhia.",
  refreshed: "Rascunho atualizado.",
  insertImage: "Inserir imagem",
  imagesLimit: (max: number) => `O documento pode ter no máximo ${max} imagens.`,
  imageRemoved: "Imagem removida do documento.",
  imageKept: `Para tirar, use ${IMAGE_TEXTS.remove}.`,
  imageProblem: (name: string) => `Imagem ${name}`,
  goToImage: "Ir à imagem",
  insertTable: "Inserir tabela",
  insertSummary: "Inserir quadro resumo",
  summaryInserted: "Quadro resumo inserido.",
  summaryNeedsContract: "O quadro resumo usa os dados de um contrato.",
  table: "Tabela",
  addRow: "Adicionar linha",
  addColumn: "Adicionar coluna",
  removeRow: "Remover linha",
  removeColumn: "Remover coluna",
  moveUp: "Mover para cima",
  moveDown: "Mover para baixo",
  removeTable: "Remover tabela",
  lastOne: "Para apagar tudo, use Remover tabela.",
  tableRemoved: "Tabela removida.",
  pasteDropped: "Colado só com o texto e as tabelas. Fontes, cores e imagens ficaram de fora.",
  pasteOver: "A tabela colada passou do limite. Confira as últimas linhas e colunas.",
  unknownKept: "Há um trecho que não pode ser editado aqui, e ele ficou no lugar. Para tirar, use Remover trecho.",
  unknownRemoved: "Trecho removido.",
  narrowColumn: "Coluna estreita demais",
  see: "Ver",
};

type DesignChange = (design: Design) => Design;
type DesignOptions = { typing?: boolean; tableLook?: TableLook; then?: Command };

const ZOOMS: readonly [SurfaceZoom, string, string][] = [
  ["fit", PAGES_PREVIEW_TEXTS.zoomFit, PAGES_PREVIEW_TEXTS.zoomFitName],
  ["100", "100%", PAGES_PREVIEW_TEXTS.zoom100Name],
  ["150", "150%", PAGES_PREVIEW_TEXTS.zoom150Name],
];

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
    ...designFields(designOf(state.doc)),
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
  designed = false,
  designedLimits = null,
  grainMerchant,
  readOnly: closed,
  seePrintRef,
  onFresh,
  onReload,
}: {
  template: Template;
  definition: DocumentDefinition;
  draftNumber: number;
  rowVersion: number;
  catalog: DocumentCatalog;
  limits: DocumentLimits;
  designed?: boolean;
  designedLimits?: DesignedLimits | null;
  grainMerchant: boolean;
  readOnly: boolean;
  seePrintRef: RefObject<(() => void) | null>;
  onFresh: (fresh: Template, wasMarked: boolean) => void;
  onReload: () => void;
}) {
  const router = useRouter();
  const company = useActiveCompany()?.company;
  const canChangeCompany = useCan("company:update");
  const queryClient = useQueryClient();
  const id = useId();
  const editorId = `${id}-editor`;
  const counterId = `${id}-counter`;
  const hintId = `${id}-hint`;
  const tooLongId = `${id}-too-long`;
  const wide = useMediaQuery("(min-width: 1440px)", true);
  const desktop = useMediaQuery("(min-width: 1024px)", true);
  const phone = useMediaQuery("(max-width: 767px)");

  const [initialDoc] = useState(() => bodyToDoc(definition.body, designFrom(definition)));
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
  const [pasteNotice, setPasteNotice] = useState<string | null>(null);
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
  const [wasMarked] = useState(template.draft?.edited_by_assistant === true);
  const [detached, setDetached] = useState(false);
  const [selected, setSelected] = useState<SurfacePart | null>(null);
  const [printing, setPrinting] = useState(false);
  const [zoom, setZoom] = useState<SurfaceZoom>("fit");
  const [zoomed, setZoomed] = useState(false);
  const [designTab, setDesignTab] = useState<"style" | "panel">(
    definition.format === 1 && template.published_version === null && definition.body.length === 0 ? "panel" : "style",
  );
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [converting, setConverting] = useState<{ change: DesignChange; then?: Command } | null>(null);
  const [convertingDraft, setConvertingDraft] = useState(false);
  const [tableDialog, setTableDialog] = useState(false);
  const [imageDialog, setImageDialog] = useState<{ purpose: ImagePurpose; tab: LibraryTab; current: string | null; used: string[] } | null>(null);
  const [imageDialogOpen, setImageDialogOpen] = useState(false);
  const [askOpen, setAskOpen] = useState(false);
  const [, setCardRequests] = useState(0);
  const [look, setLook] = useState<PageLook | null>(null);
  const [seen, setSeen] = useState<{ status: string; data: unknown; signed: boolean } | null>(null);
  const region = useRef<HTMLElement>(null);
  const scroll = useRef({ region: 0, page: 0 });
  const typingSession = useRef(0);
  const undoToast = useRef<string | number | null>(null);
  const toText = useRef(false);
  const cardFocus = useRef<string | null>(null);
  const settingsFocus = useReturnFocus();
  const signaturesBox = useRef<HTMLDivElement>(null);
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
    stopWhenForbidden: designed,
    onSaved: (saved) => {
      setSaveErrors([]);
      queryClient.setQueryData(formsKeys.template(template.id), saved);
    },
    onInvalid: (details) => setSaveErrors(details),
  });

  if (autosave.state.kind === "failed" && !failedOnce) setFailedOnce(true);

  const forbidden = designed && autosave.state.kind === "failed" && autosave.state.forbidden === true;
  const readOnly = closed || detached || forbidden;

  const leaveGuard = useLeaveGuard(
    () => (detached || autosave.state.kind === "failed" ? "ask" : autosave.hasPending() || autosave.state.kind === "saving" ? "flush" : "leave"),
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
      if (detached || autosave.state.kind === "failed" || autosave.hasPending()) event.preventDefault();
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
  }, [autosave, detached]);

  const expireUndoToast = () => {
    if (undoToast.current !== null) notify.dismiss(undoToast.current);
    undoToast.current = null;
  };

  const offerUndo = (message: string) => {
    undoToast.current = notify.success(message, {
      action: { label: EDITOR_TEXTS.undo, onClick: () => undoToast.current !== null && editor.current?.undo() },
    });
  };

  const focusRequested = () => {
    const target = cardFocus.current ? document.querySelector<HTMLElement>(`[data-path="${cardFocus.current}"]`) : null;
    if (!target) return false;
    cardFocus.current = null;
    target.focus();
    return true;
  };

  useEffect(() => {
    if (cardFocus.current && desktop) focusRequested();
  });

  const focusTextOnClose = (event: Event) => {
    if (!toText.current) return;
    toText.current = false;
    event.preventDefault();
    editor.current?.focus();
  };

  const left = useRef(false);

  useEffect(() => {
    left.current = false;
    return () => {
      left.current = true;
      if (previewTimer.current) clearTimeout(previewTimer.current);
      if (undoToast.current !== null) notify.dismiss(undoToast.current);
    };
  }, []);

  const typingElsewhere =
    freeFieldDialog !== null || dialog !== null || tableDialog || imageDialogOpen || converting !== null || convertingDraft;
  const holding = useRef(typingElsewhere);
  const missedFocus = useRef(false);
  const comparing = useRef(false);
  const saveState = useRef(autosave.state);
  const conflicting = conflict || autosave.state.kind === "conflict";

  useEffect(() => {
    holding.current = typingElsewhere;
    saveState.current = autosave.state;
    if (!designed || readOnly || conflicting) return;
    const compare = async () => {
      if (holding.current) {
        missedFocus.current = true;
        return;
      }
      if (comparing.current || document.visibilityState !== "visible" || autosave.isSaving()) return;
      comparing.current = true;
      const fresh = await fetchTemplate(template.id).catch(() => null);
      comparing.current = false;
      if (left.current || !fresh?.draft || autosave.isSaving() || fresh.draft.row_version <= autosave.rowVersion()) return;
      if (holding.current) {
        missedFocus.current = true;
        return;
      }
      if (autosave.hasPending() || saveState.current.kind === "failed" || saveState.current.kind === "conflict") {
        setConflict(true);
        return;
      }
      left.current = true;
      onFresh(fresh, wasMarked);
    };
    const onFocus = () => void compare();
    if (missedFocus.current && !typingElsewhere) {
      missedFocus.current = false;
      onFocus();
    }
    window.addEventListener("focus", onFocus);
    return () => window.removeEventListener("focus", onFocus);
  }, [autosave, conflicting, designed, onFresh, readOnly, template.id, typingElsewhere, wasMarked]);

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

  const design = designOf(doc.current);
  const imageErrors: Record<string, string> = {};
  for (const detail of fieldErrors) {
    if (!/^body\.\d+\.(image_id|width_mm)$/.test(detail.path)) continue;
    const range = pathToRange(doc.current, detail.path);
    const imageId = range && (doc.current.nodeAt(range.from)?.attrs.image_id as string | undefined);
    if (imageId) imageErrors[imageId] = detail.message;
  }
  const usedImages = imageIds(doc.current);
  const logo = design?.header?.logo ?? null;
  const images = useEditorImages(usedImages, imageErrors);
  const logoId = logo?.source === "template" ? logo.logo_id : null;
  const templateLogo = useEditorImages(logoId ? [logoId] : [], {}, "logo");
  const companyLogo = company?.logo ?? null;
  const companyLogoFile = useQuery({
    ...companyLogoQueryOptions(company?.id ?? "", companyLogo?.updated_at ?? ""),
    enabled: company !== undefined && companyLogo !== null && logo?.source === "company",
  });
  const logoBlob = logo?.source === "company" ? (companyLogo ? companyLogoFile.data : undefined) : logoId ? (templateLogo[logoId]?.blob ?? undefined) : undefined;
  const image = designed && snapshot ? imageAt(snapshot.state) : null;
  const table = designed && snapshot ? tableAt(snapshot.state) : null;
  const tableLook = PRESET_TABLE_LOOKS[design?.style.preset ?? "classico"];
  const signed = signatures !== null;
  if (designed && (seen?.status !== preview.status || seen.data !== preview.data || seen.signed !== signed)) {
    setSeen({ status: preview.status, data: preview.data, signed });
    if (preview.status === "ready") setLook({ signed, marks: pageMarks(doc.current, preview.data?.page_starts ?? []) });
    else if (preview.status === "error" || look?.signed !== signed) setLook({ signed, marks: [] });
  }
  const designErrors: Record<string, string> = {};
  for (const detail of [...(preview.data?.details ?? []).filter(({ path }) => path === "header.logo"), ...fieldErrors]) if (/^(header|footer|style)\b/.test(detail.path)) designErrors[detail.path] = detail.message;

  const announce = (text: string) => {
    setAnnouncement("");
    window.setTimeout(() => setAnnouncement(text), 50);
  };

  const showTab = (target: "text" | "panel" | "preview") => {
    if (designed) {
      if (target === "panel") {
        setDesignTab("panel");
        if (!desktop) setSettingsOpen(true);
      } else showPrint(target === "preview");
      return;
    }
    if (wide) return;
    if (desktop) {
      if (target !== "text") setSideTab(target);
      return;
    }
    setTab(target);
  };

  const showPrint = (print: boolean, focusText = true) => {
    if (print === printing) return;
    if (print) scroll.current = { region: region.current?.scrollTop ?? 0, page: window.scrollY };
    setPrinting(print);
    if (print) return;
    window.setTimeout(() => {
      if (region.current) region.current.scrollTop = scroll.current.region;
      window.scrollTo?.(0, scroll.current.page);
      if (focusText && !phone) editor.current?.focus();
    }, 0);
  };

  const seePrint = () => {
    showTab("preview");
    region.current?.scrollIntoView({ block: "start" });
  };

  useEffect(() => {
    seePrintRef.current = seePrint;
    return () => {
      seePrintRef.current = null;
    };
  });

  const focusBodyRange = (range: { from: number; to: number } | null) => {
    showTab("text");
    window.setTimeout(() => {
      if (range) editor.current?.select(range.from, range.to);
      else editor.current?.focus();
    }, 0);
  };

  const run = (command: Command) => editor.current?.run(command);

  const applyDesign = (design: Design, then?: Command) => {
    typingSession.current += 1;
    const group = `design-${typingSession.current}`;
    editor.current?.setDesign(design, { group });
    if (then) editor.current?.run(then, { focus: false, group });
    typingSession.current += 1;
  };

  const convert = async ({ change, then }: { change: DesignChange; then?: Command }) => {
    const converted = designFrom(await convertDefinition(latest));
    if (!converted) return;
    applyDesign(change(converted), then);
    if (then) toText.current = true;
    else showPrint(true);
    offerUndo(EDITOR_TEXTS.converted);
  };

  const convertEmptyDraft = async (change: DesignChange, then?: Command) => {
    if (convertingDraft) return;
    const focused = document.activeElement;
    setConvertingDraft(true);
    try {
      const converted = designFrom(await convertDefinition(latest));
      if (converted) applyDesign(change(converted), then);
    } catch (error) {
      notify.error(isApiError(error) ? error.message : EDITOR_TEXTS.convertFailed);
    }
    setConvertingDraft(false);
    window.setTimeout(() => {
      if (then) editor.current?.focus();
      else if (document.activeElement === document.body && focused instanceof HTMLElement) focused.focus();
    }, 0);
  };

  const changeDesign = (change: DesignChange, { typing = false, tableLook, then }: DesignOptions = {}) => {
    if (readOnly) return;
    const current = designOf(doc.current);
    const untouched = template.published_version === null && isDocEmpty(doc.current) && signatures === null && freeFields.length === 0;
    if (current) editor.current?.setDesign(change(current), { group: typing ? `design-${typingSession.current}` : undefined, tableLook });
    else if (untouched) void convertEmptyDraft(change, then);
    else setConverting({ change, then });
  };

  const insertBlock = (command: Command) => {
    const insert: Command = (state, dispatch) =>
      command(focusedOnce.current ? state : state.apply(state.tr.setSelection(Selection.atEnd(state.doc))), dispatch);
    if (!design) {
      changeDesign((value) => value, { then: insert });
      return;
    }
    toText.current = true;
    editor.current?.run(insert, { focus: false });
  };

  const openLibrary = (purpose: ImagePurpose, tab: LibraryTab, current: string | null) => {
    setImageDialog({ purpose, tab, current, used: purpose === "image" ? usedImages : logoId ? [logoId] : [] });
    setImageDialogOpen(true);
  };

  const chooseImage = (chosen: TemplateImage) => {
    setImageDialogOpen(false);
    if (imageDialog?.purpose === "logo") {
      changeDesign((value) => (value.header ? { ...value, header: { ...value.header, logo: { source: "template", logo_id: chosen.id } } } : value));
    } else if (imageDialog?.current) editor.current?.run(setImage({ image_id: chosen.id }), { focus: false });
    else insertBlock(insertImage(chosen.id));
  };

  const onImage = (action: "replace" | "remove" | "kept") => {
    if (action === "kept") return setPasteNotice(EDITOR_TEXTS.imageKept);
    const selectedImage = editor.current?.selectedImage();
    if (!selectedImage) return;
    if (action === "replace") {
      toText.current = true;
      openLibrary("image", "send", selectedImage.image_id);
    } else {
      run(removeSelectedBlock);
      offerUndo(EDITOR_TEXTS.imageRemoved);
    }
  };

  const imageActions = (): CardAction[] => {
    if (!image) return [];
    const move = (step: -1 | 1) => () => editor.current?.run(moveSelectedBlock(step), { focus: false });
    return [
      { key: "replace", label: IMAGE_TEXTS.replace, reason: null, wide: true, onSelect: () => openLibrary("image", "library", image.image_id) },
      { key: "up", label: EDITOR_TEXTS.moveUp, reason: null, disabled: image.index === 0, onSelect: move(-1) },
      { key: "down", label: EDITOR_TEXTS.moveDown, reason: null, disabled: image.index === doc.current.childCount - 1, onSelect: move(1) },
      { key: "remove", label: IMAGE_TEXTS.remove, reason: null, destructive: true, onSelect: () => onImage("remove") },
    ];
  };

  const insertSummary = () => {
    insertBlock(insertTable(summaryTable(dataSource, tableLook), true));
    if (design) notify.success(EDITOR_TEXTS.summaryInserted);
  };

  const tableActions = (place: "card" | "menu"): CardAction[] => {
    if (!table || !designedLimits) return [];
    const add = addProblems(doc.current, table, designedLimits);
    const index = doc.current.resolve(table.pos).index(0);
    const change = (command: Command) => () => {
      toText.current = place === "menu";
      editor.current?.run(command, { focus: false });
    };
    return [
      { key: "add-row", label: EDITOR_TEXTS.addRow, reason: add.row, onSelect: change(addRow) },
      { key: "add-column", label: EDITOR_TEXTS.addColumn, reason: add.column, onSelect: change(addColumn) },
      { key: "remove-row", label: EDITOR_TEXTS.removeRow, reason: table.node.childCount === 1 ? EDITOR_TEXTS.lastOne : null, onSelect: change(removeRow) },
      { key: "remove-column", label: EDITOR_TEXTS.removeColumn, reason: table.columns.length === 1 ? EDITOR_TEXTS.lastOne : null, onSelect: change(removeColumn) },
      { key: "up", label: EDITOR_TEXTS.moveUp, reason: null, disabled: index === 0, onSelect: change(moveTable(-1)) },
      { key: "down", label: EDITOR_TEXTS.moveDown, reason: null, disabled: index === doc.current.childCount - 1, onSelect: change(moveTable(1)) },
      {
        key: "remove",
        label: EDITOR_TEXTS.removeTable,
        reason: null,
        destructive: true,
        onSelect: () => {
          toText.current = place === "menu";
          run(removeTable);
          offerUndo(EDITOR_TEXTS.tableRemoved);
        },
      },
    ];
  };

  const selectPart = (part: SurfacePart) => {
    setSelected(part);
    announce(part === "header" ? EDITOR_TEXTS.headerSelected : EDITOR_TEXTS.footerSelected);
    const current = designOf(doc.current);
    if (part === "header" && !current?.header) changeDesign((value) => ({ ...value, header: value.header ?? newHeader(name, companyLogo !== null) }));
    if (part === "footer" && !current?.footer) changeDesign((value) => ({ ...value, footer: value.footer ?? newFooter() }));
  };

  const focusCard = (path?: string) => {
    if (!desktop) setSettingsOpen(true);
    window.setTimeout(() => {
      const target = path ? document.querySelector<HTMLElement>(`[data-path="${path}"]`) : null;
      const card = target ?? document.querySelector<HTMLElement>("[data-card-first]");
      (card?.matches("fieldset, [role=radiogroup], [role=group]") ? card.querySelector<HTMLElement>("[role=radio][aria-checked=true], button") : card)?.focus();
    }, 0);
  };

  const focusPart = (part: SurfacePart) => document.querySelector<HTMLElement>(`[data-page-part="${part}"]`)?.focus();

  const leaveText = (edge: "start" | "end") => {
    const part = edge === "start" ? "header" : "footer";
    focusPart(part);
    if (design?.[part]) selectPart(part);
  };

  const focusField = (range: { from: number; to: number }, path: string) => {
    showPrint(false, false);
    window.setTimeout(() => {
      editor.current?.select(range.from, range.to);
      cardFocus.current = path;
      setSelected(null);
      setCardRequests((value) => value + 1);
      if (!desktop) setSettingsOpen(true);
    }, 0);
  };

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
      dispatch?.(state.tr.setSelection(Selection.findFrom(state.doc.resolve(state.doc.content.size), -1, true) ?? Selection.atEnd(state.doc)));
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
      const column = detail.message.startsWith(EDITOR_TEXTS.narrowColumn) ? /^body\.\d+\.rows\.\d+\.(\d+)/.exec(detail.path)?.[1] : undefined;
      const imageId = range && (doc.current.nodeAt(range.from)?.attrs.image_id as string | undefined);
      if (range && imageId) {
        const imageName = images[imageId]?.name;
        return { key, text: `${imageName ? EDITOR_TEXTS.imageProblem(imageName) : IMAGE_TEXTS.heading}: ${detail.message}`, onSelect: () => focusField(range, "image.width_mm") };
      }
      return { key, text, onSelect: () => (range && column ? focusField(range, `table.columns.${column}.width`) : focusBodyRange(range)) };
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
    const part = /^(header|footer|style)\b/.exec(detail.path)?.[1];
    if (part) {
      const label = part === "header" ? EDITOR_TEXTS.insertHeader : part === "footer" ? EDITOR_TEXTS.insertFooter : EDITOR_TEXTS.tabStyle;
      return {
        key,
        text: `${label}: ${detail.message}`,
        onSelect: () => {
          showPrint(false, false);
          if (part === "style") setDesignTab("style");
          else setSelected(part as SurfacePart);
          focusCard(detail.path.replace(".logo_id", ""));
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

  const showConflict = !detached && conflicting;

  const problemsResolved = hadProblems && problems !== null && problems.length === 0;

  const counter = (
    <div id={counterId} className={cn("flex items-center gap-1 text-sm text-muted-foreground tabular-nums", nearLimit && "font-semibold text-foreground", (charsOver || chipsOver) && "text-destructive")}>
      {nearLimit || charsOver || chipsOver ? <TriangleAlert aria-hidden="true" className="size-4" /> : null}
      {EDITOR_TEXTS.counter(counts.chars, limits.chars, totalChips, limits.chips)}
    </div>
  );

  const { images: imagesMax, image_width_mm: imageRange } = designedLimits ?? {};
  const otherCells = designedLimits ? cellCount(doc.current) : 0;
  const contractSource = dataSource === "purchase_contract" || dataSource === "sale_contract";
  const tableReason = designedLimits && (table ? TOOLBAR_TEXTS.notInTable : sizeProblem(1, 1, otherCells, designedLimits));
  const summaryReason = !contractSource ? EDITOR_TEXTS.summaryNeedsContract : designedLimits && sizeProblem(2, 10, otherCells, designedLimits);
  const menuItem = (key: string, label: string, reason: string | null, onSelect: () => void, disabled = false, destructive = false) => (
    <DropdownMenuItem key={key} variant={destructive ? "destructive" : "default"} disabled={disabled || reason !== null} onSelect={onSelect} className="flex-col items-start gap-0 max-md:min-h-11 max-md:justify-center">
      {label}
      {reason ? <span className="text-xs">{reason}</span> : null}
    </DropdownMenuItem>
  );

  const tableMenu = table ? (
    <DropdownMenu>
      <DropdownMenuTrigger asChild>
        <Button type="button" variant="outline" size="sm" className="h-8 max-md:h-11" disabled={readOnly || printing}>
          <Table2 aria-hidden="true" data-icon="inline-start" />
          {EDITOR_TEXTS.table}
        </Button>
      </DropdownMenuTrigger>
      <DropdownMenuContent align="start" className="w-auto max-w-72 min-w-56" onCloseAutoFocus={focusTextOnClose}>
        {tableActions("menu").map((action) => menuItem(action.key, action.label, action.reason, action.onSelect, action.disabled, action.destructive))}
      </DropdownMenuContent>
    </DropdownMenu>
  ) : null;

  const insertMenu = designed ? (
    <DropdownMenu>
      <DropdownMenuTrigger asChild>
        <Button type="button" variant="outline" size="sm" className="h-8 max-md:h-11" disabled={readOnly || printing || convertingDraft}>
          <Plus aria-hidden="true" data-icon="inline-start" />
          {EDITOR_TEXTS.insert}
        </Button>
      </DropdownMenuTrigger>
      <DropdownMenuContent align="start" className="w-auto max-w-72 min-w-56" onCloseAutoFocus={focusTextOnClose}>
        {imageRange && imagesMax !== undefined
          ? menuItem("image", EDITOR_TEXTS.insertImage, usedImages.length >= imagesMax ? EDITOR_TEXTS.imagesLimit(imagesMax) : null, () => openLibrary("image", "send", null))
          : null}
        {designedLimits ? menuItem("table", EDITOR_TEXTS.insertTable, tableReason, () => setTableDialog(true)) : null}
        {designedLimits && (!contractSource || SUMMARY_SOURCES.includes(dataSource)) ? menuItem("summary", EDITOR_TEXTS.insertSummary, summaryReason, insertSummary) : null}
        {menuItem("page-break", TOOLBAR_TEXTS.pageBreak, null, actions.pageBreak)}
        {menuItem("header", EDITOR_TEXTS.insertHeader, null, () => selectPart("header"))}
        {menuItem("footer", EDITOR_TEXTS.insertFooter, null, () => selectPart("footer"))}
        {menuItem("signatures", EDITOR_TEXTS.insertSignatures, null, () => {
          showTab("panel");
          window.setTimeout(() => signaturesBox.current?.querySelector<HTMLElement>("[role=textbox], button")?.focus(), 0);
        })}
      </DropdownMenuContent>
    </DropdownMenu>
  ) : null;

  const formatting = (
    <>
      <EditorToolbar
        ref={toolbar}
        state={snapshot ? toolbarState(snapshot.state) : ({ marks: [], style: "paragraph", align: "justify", list: null, inTable: false } as ToolbarState)}
        canUndo={snapshot?.canUndo ?? false}
        canRedo={snapshot?.canRedo ?? false}
        actions={actions}
        controls={editorId}
        phone={phone}
        disabled={readOnly || printing}
        insertMenu={insertMenu}
        tableMenu={tableMenu}
      />
      {designed ? null : <p className="text-xs text-muted-foreground">{EDITOR_TEXTS.printNote}</p>}
      {pasteNotice ? (
        <p role="status" className="flex items-center gap-2 text-sm">
          <Info aria-hidden="true" className="size-4 shrink-0" />
          {pasteNotice}
          <Button type="button" variant="ghost" size="sm" onClick={() => setPasteNotice(null)} aria-label={EDITOR_TEXTS.close}>
            <X aria-hidden="true" />
          </Button>
        </p>
      ) : null}
    </>
  );

  const textBox = (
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
            className={designed ? undefined : "min-h-64 rounded-md border bg-background p-4 focus-within:ring-2 focus-within:ring-ring"}
            onFocus={() => {
              focusedOnce.current = true;
              setSelected(null);
            }}
          >
            <ProseEditor
              ref={editor}
              variant="document"
              id={editorId}
              initialDoc={initialDoc}
              chips={chips}
              readOnly={readOnly}
              page={designed ? look : null}
              onLeave={designed ? leaveText : undefined}
              highlight={highlight ? { from: highlight.from, to: highlight.to } : null}
              ariaLabel={EDITOR_TEXTS.editorLabel}
              ariaDescribedBy={counts.chips === 0 ? `${counterId} ${hintId}` : counterId}
              onChange={(next) => {
                doc.current = next;
                expireUndoToast();
                setPasteNotice(null);
                changed({});
              }}
              onSnapshot={setSnapshot}
              onTrigger={(pos) => setPicker({ kind: "body", trigger: pos })}
              onPasteNotice={({ dropped, over }) =>
                setPasteNotice([over ? EDITOR_TEXTS.pasteOver : null, dropped ? (design ? EDITOR_TEXTS.pasteDropped : EDITOR_TEXTS.pasteNotice) : null].filter(Boolean).join(" "))
              }
              onCard={() => focusCard()}
              onUnknownBlock={(event) => (event === "removed" ? offerUndo(EDITOR_TEXTS.unknownRemoved) : setPasteNotice(EDITOR_TEXTS.unknownKept))}
              images={images}
              onImage={onImage}
              tables={design && designedLimits ? { limits: designedLimits, look: tableLook } : null}
              onToolbar={() => toolbar.current?.querySelector<HTMLElement>("button, [role=combobox]")?.focus()}
              onAnnounce={announce}
              className="min-h-56"
            />
          </div>
        }
      />
  );

  const textNotes = (
    <>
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
    </>
  );

  const textPane = (
    <div className="flex min-h-0 flex-col gap-2">
      {formatting}
      {textBox}
      {textNotes}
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
      <div ref={signaturesBox}>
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

  const selectedCard =
    selected === "header" ? (
      <HeaderCard
        header={design?.header ?? null}
        errors={designErrors}
        disabled={readOnly || convertingDraft}
        onShow={(show) => changeDesign((value) => ({ ...value, header: show ? newHeader(name, companyLogo !== null) : null }))}
        logo={{
          company: { exists: companyLogo !== null, blob: companyLogoFile.data, canChange: canChangeCompany },
          template: { name: logoId ? (templateLogo[logoId]?.name ?? null) : null, blob: logoBlob },
          onPick: (tab) => openLibrary("logo", tab, logoId),
        }}
        onChange={(header, typing) => changeDesign((value) => ({ ...value, header }), { typing })}
      />
    ) : selected === "footer" ? (
      <FooterCard
        footer={design?.footer ?? null}
        errors={designErrors}
        disabled={readOnly || convertingDraft}
        onChange={(footer, typing) => changeDesign((value) => ({ ...value, footer }), { typing })}
      />
    ) : image && imageRange ? (
      <ImageCard
        image={image}
        range={imageRange}
        name={images[image.image_id]?.name ?? null}
        message={images[image.image_id]?.missing ? IMAGE_TEXTS.missing : (images[image.image_id]?.message ?? null)}
        actions={imageActions()}
        disabled={readOnly}
        onChange={(change, typing) => editor.current?.run(setImage(change), { focus: false, group: typing ? `image-${typingSession.current}` : undefined })}
      />
    ) : table ? (
      <TableCard
        table={table}
        actions={tableActions("card")}
        disabled={readOnly}
        onTable={(change) => editor.current?.run(setTable(change), { focus: false })}
        onColumn={(column, change, typing) =>
          editor.current?.run(setColumn(column, change), { focus: false, group: typing ? `table-${typingSession.current}-${column}` : undefined })
        }
      />
    ) : null;

  const settings = (
    <div
      className="flex flex-col gap-4"
      onBlur={() => {
        typingSession.current += 1;
      }}
      onKeyDown={(event) => {
        if (event.key !== "Escape" || !(selected || table || image) || !desktop || event.defaultPrevented) return;
        event.preventDefault();
        if (selected) focusPart(selected);
        else editor.current?.focus();
      }}
    >
      {selectedCard}
      <Tabs value={designTab} onValueChange={(value) => setDesignTab(value as "style" | "panel")}>
        <TabsList className="w-full max-md:h-auto">
          <TabsTrigger value="style" className="max-md:h-11">{EDITOR_TEXTS.tabStyle}</TabsTrigger>
          <TabsTrigger value="panel" className="max-md:h-11">{EDITOR_TEXTS.tabPanel}</TabsTrigger>
        </TabsList>
        <TabsContent value="style" className="pt-2">
          <StylePanel
            style={design?.style ?? PRESETS.classico}
            adjusted={design !== null && (isAdjusted(design.style) || tablesOf(doc.current).some(({ node }) => node.attrs.look !== tableLook))}
            hasTitle={doc.current.children.some((node) => node.type.name === "heading" && node.attrs.level === 1)}
            errors={designErrors}
            disabled={readOnly || convertingDraft}
            onPreset={(preset) => changeDesign((value) => ({ ...value, style: PRESETS[preset] }), { tableLook: PRESET_TABLE_LOOKS[preset] })}
            onChange={(style) => changeDesign((value) => ({ ...value, style }))}
          />
        </TabsContent>
        <TabsContent value="panel" className="pt-2">
          {panelPane}
        </TabsContent>
      </Tabs>
    </div>
  );

  const previewWarnings = [...new Set(preview.data?.warnings?.map(({ message }) => message))];

  const imageProblem = previewDetails.find(({ path }) => /^body\.\d+\.image_id$/.test(path));
  const imageProblemRange = imageProblem ? pathToRange(doc.current, imageProblem.path) : null;
  const imageProblems =
    imageProblem && imageProblemRange ? (
      <Alert variant="warning" role="presentation">
        <TriangleAlert aria-hidden="true" />
        <AlertDescription className="flex flex-col items-start gap-2">
          {imageProblem.message}
          <Button type="button" variant="outline" size="sm" className="max-md:h-11" onClick={() => focusBodyRange(imageProblemRange)}>
            {EDITOR_TEXTS.goToImage}
          </Button>
        </AlertDescription>
      </Alert>
    ) : null;

  const pagePane = (
    <section
      ref={region}
      aria-labelledby={`${id}-page`}
      className="flex min-w-0 flex-col gap-3 lg:h-[calc(100dvh-12rem)] lg:min-h-[32rem] lg:overflow-y-auto"
    >
      <h2 id={`${id}-page`} className="sr-only">
        {EDITOR_TEXTS.region}
      </h2>
      <div className="flex flex-col gap-2 bg-background max-lg:contents lg:sticky lg:top-0 lg:z-10">
        <div className="flex flex-col gap-2 bg-background max-lg:sticky max-lg:top-(--header-height,3.5rem) max-lg:z-10">
          {formatting}
          {printing ? <p className="text-sm text-muted-foreground">{EDITOR_TEXTS.editFirst}</p> : null}
        </div>
        <div className="flex flex-wrap items-center justify-between gap-2 pb-2">
          <Button type="button" variant="outline" size="sm" className="max-md:h-11" aria-pressed={printing} aria-label={printing ? EDITOR_TEXTS.backToEdit : EDITOR_TEXTS.seePrint} onClick={() => showPrint(!printing)}>
            {printing ? <Pencil aria-hidden="true" data-icon="inline-start" /> : <Eye aria-hidden="true" data-icon="inline-start" />}
            {printing ? EDITOR_TEXTS.backToEdit : phone ? EDITOR_TEXTS.see : EDITOR_TEXTS.seePrint}
          </Button>
          {printing ? null : (
            <ToggleGroup.Root
              type="single"
              value={zoom}
              onValueChange={(value) => {
                if (!value) return;
                setZoom(value as SurfaceZoom);
                setZoomed(true);
              }}
              aria-label={PAGES_PREVIEW_TEXTS.zoomGroup}
              className="inline-flex rounded-md bg-(--control) shadow-(--control-shadow)"
            >
              {ZOOMS.map(([value, label, zoomName]) => (
                <ToggleGroup.Item
                  key={value}
                  value={value}
                  aria-label={zoomName}
                  className="h-8 rounded-md px-3 text-sm outline-none focus-visible:ring-2 focus-visible:ring-ring data-[state=on]:bg-accent data-[state=on]:font-medium max-md:h-11"
                >
                  {label}
                </ToggleGroup.Item>
              ))}
            </ToggleGroup.Root>
          )}
          {desktop ? null : (
            <Button type="button" variant="outline" size="sm" className="max-md:hidden" onClick={() => setSettingsOpen(true)}>
              <SlidersHorizontal aria-hidden="true" data-icon="inline-start" />
              {EDITOR_TEXTS.settings}
            </Button>
          )}
        </div>
      </div>
      <div role="status" className={previewWarnings.length > 0 ? undefined : "sr-only"}>
        {previewWarnings.length > 0 ? (
          <Alert variant="info" role="presentation">
            <Info aria-hidden="true" />
            <AlertDescription>
              {previewWarnings.map((message) => (
                <p key={message}>{message}</p>
              ))}
            </AlertDescription>
          </Alert>
        ) : null}
      </div>
      <div role="status" className={imageProblems ? undefined : "sr-only"}>
        {imageProblems}
      </div>
      {printing ? (
        <>
          <p className="text-sm text-muted-foreground">{EDITOR_TEXTS.printLine}</p>
          {previewPane}
        </>
      ) : null}
      <div hidden={printing} className={cn("flex-col gap-3", !printing && "flex")}>
        {phone && zoom === "fit" && !zoomed ? <p className="text-sm text-muted-foreground">{EDITOR_TEXTS.tapToWrite}</p> : null}
        {preview.notice && !printing ? (
          <p role={preview.notice.role} className="text-sm">
            {preview.notice.text}
          </p>
        ) : null}
        <PageSurface
          design={design}
          logo={logoBlob}
          zoom={zoom}
          chips={chips}
          signatures={signatures}
          pageCount={preview.data?.page_count ?? null}
          dimmed={preview.status !== "ready"}
          selected={selected}
          locked={readOnly}
          onSelect={selectPart}
          onCard={() => focusCard()}
          onText={() => editor.current?.focus()}
        >
          {textBox}
        </PageSurface>
        {textNotes}
        <p role="status" className="text-sm text-muted-foreground tabular-nums empty:hidden">
          {preview.data?.page_count ? pagesText(preview.data.page_count) : null}
        </p>
        {tooLong && !printing ? (
          <Alert variant="destructive" id={tooLongId} tabIndex={-1}>
            <TriangleAlert aria-hidden="true" />
            <AlertDescription>{EDITOR_TEXTS.tooLong}</AlertDescription>
          </Alert>
        ) : null}
      </div>
    </section>
  );

  const publishButton = (
    <Button
      type="button"
      onClick={() => void startPublish()}
      aria-disabled={tooLong || readOnly || undefined}
      aria-describedby={tooLong ? tooLongId : undefined}
      disabled={readOnly}
      className="max-md:flex-1"
    >
      {EDITOR_TEXTS.publish}
    </Button>
  );

  const neverPublished = template.published_version === null;
  const canAsk = designed && !readOnly && company?.assistant_enabled === true;
  const changeAskOpen = (open: boolean) => {
    if (open) void autosave.flush();
    setAskOpen(open);
  };
  const askClaude = canAsk ? (
    <AskClaudePopover
      open={askOpen}
      onOpenChange={changeAskOpen}
      phone={phone}
      templateName={name}
      saving={autosave.state.kind === "saving" ? "saving" : autosave.state.kind === "failed" || autosave.state.kind === "conflict" ? "failed" : "saved"}
    />
  ) : null;
  const marked = template.draft?.edited_by_assistant === true;
  const menuEntries: MenuEntry[] = [
    ...(canAsk && phone ? [{ kind: "action" as const, label: CLAUDE_TEXTS.ask, onSelect: () => changeAskOpen(true) }] : []),
    { kind: "action", label: EDITOR_TEXTS.rename, onSelect: () => setDialog("rename") },
    { kind: "action", label: EDITOR_TEXTS.copy, onSelect: () => setDialog("copy") },
    neverPublished
      ? { kind: "destructive", label: EDITOR_TEXTS.remove, onSelect: () => setDialog("delete") }
      : { kind: "action", label: EDITOR_TEXTS.discard, onSelect: () => setDialog("discard") },
  ];

  const saveStatus = <SaveStatus state={autosave.state} onRetry={() => void autosave.flush()} savedAfterFailure={failedOnce} />;

  const reloadButton = (
    <Button type="button" variant="outline" size="sm" className="self-start max-md:h-11" onClick={onReload}>
      {EDITOR_TEXTS.reload}
    </Button>
  );

  const section = (labelId: string, title: string, content: ReactNode, className?: string) => (
    <section aria-labelledby={labelId} className={cn("flex min-h-0 min-w-0 flex-col gap-3 overflow-auto p-3", className)}>
      <h2 id={labelId} className={cn("text-lg font-semibold", !wide && "sr-only")}>
        {title}
      </h2>
      {content}
    </section>
  );

  const badges = (
    <>
      <StatusBadge variant="outline" icon={FileText} label={TEXTS.documentBadge} />
      <StatusBadge
        variant={neverPublished ? "outline" : "info"}
        icon={Pencil}
        label={neverPublished ? EDITOR_TEXTS.draft : EDITOR_TEXTS.draftOf(draftNumber)}
      />
    </>
  );
  const actionsMenu = <ActionsMenu label={EDITOR_TEXTS.moreActions} entries={readOnly ? [] : menuEntries} />;

  return (
    <div className="flex min-w-0 flex-col gap-3">
      <DocumentTitle title={EDITOR_TEXTS.pageTitle(name)} />
      <PageBreadcrumb trail={[{ label: TEXTS.areaGroup }, { label: TEXTS.templates, href: TEMPLATES_PATH }]} current={name} />
      {designed ? (
        <PageHeader
          title={name}
          badges={
            <>
              {badges}
              {phone ? actionsMenu : null}
            </>
          }
          description={!closed && template.published_version !== null ? EDITOR_TEXTS.stillValid(template.published_version) : undefined}
          actions={
            phone ? undefined : (
              <>
                {saveStatus}
                {askClaude}
                {actionsMenu}
              </>
            )
          }
          primaryAction={phone ? undefined : publishButton}
          className="pb-0"
        />
      ) : (
        <div role="toolbar" aria-label="Ferramentas do modelo" className="flex flex-wrap items-center gap-2">
          <h1 className="text-xl font-semibold wrap-anywhere">{name}</h1>
          <Button type="button" variant="ghost" size="icon" className="size-8 max-md:size-11" aria-label={EDITOR_TEXTS.rename} disabled={readOnly} onClick={() => setDialog("rename")}>
            <Pencil aria-hidden="true" />
          </Button>
          {badges}
          {phone ? null : saveStatus}
          <span className="ml-auto flex items-center gap-2">
            {actionsMenu}
            {phone ? null : publishButton}
          </span>
        </div>
      )}
      {closed ? (
        <Alert variant="info">
          <Info aria-hidden="true" />
          <AlertDescription>{EDITOR_TEXTS.archived}</AlertDescription>
        </Alert>
      ) : null}
      {marked ? <AssistantMarkAlert action={{ label: EDITOR_TEXTS.seePrint, onClick: seePrint }} /> : null}
      {detached ? (
        <Alert variant="warning">
          <TriangleAlert aria-hidden="true" />
          <AlertDescription className="flex flex-col gap-2">
            {EDITOR_TEXTS.detached}
            {reloadButton}
          </AlertDescription>
        </Alert>
      ) : null}
      {forbidden ? (
        <Alert variant="destructive" role="alert">
          <TriangleAlert aria-hidden="true" />
          <AlertDescription>{EDITOR_TEXTS.forbidden}</AlertDescription>
        </Alert>
      ) : null}
      {phone && phoneNoticeOpen && !designed ? (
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
      {designed ? (
        <main className={cn("min-w-0", desktop && "grid grid-cols-[minmax(0,1fr)_320px] gap-4", phone && "pb-24")}>
          {pagePane}
          {desktop ? (
            <section aria-labelledby={`${id}-settings`} className="surface min-w-0 overflow-y-auto p-4 lg:h-[calc(100dvh-12rem)] lg:min-h-[32rem]">
              <h2 id={`${id}-settings`} className="sr-only">
                {EDITOR_TEXTS.panel}
              </h2>
              {settings}
            </section>
          ) : (
            <Sheet open={settingsOpen} onOpenChange={setSettingsOpen}>
              <SheetContent
                {...settingsFocus}
                onOpenAutoFocus={(event) => {
                  settingsFocus.onOpenAutoFocus();
                  if (focusRequested()) event.preventDefault();
                }}
                side={phone ? "bottom" : "right"} className="overflow-y-auto max-md:max-h-[85dvh]">
                <SheetHeader>
                  <SheetTitle>{EDITOR_TEXTS.settings}</SheetTitle>
                  <SheetDescription>{EDITOR_TEXTS.settingsHelp}</SheetDescription>
                </SheetHeader>
                <div className="px-4 pb-4">{settings}</div>
              </SheetContent>
            </Sheet>
          )}
        </main>
      ) : wide ? (
        <main className="grid min-h-[70vh] grid-cols-[320px_minmax(520px,1fr)_minmax(0,1fr)] divide-x surface">
          {section(`${id}-panel`, EDITOR_TEXTS.panesPanel, panelPane)}
          {section(`${id}-text`, EDITOR_TEXTS.panesText, textPane)}
          {section(`${id}-preview`, EDITOR_TEXTS.panesPreview, previewPane)}
        </main>
      ) : desktop ? (
        <main className="grid min-h-[70vh] grid-cols-2 divide-x surface">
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
          {designed ? (
            <Button type="button" variant="outline" className="flex-1" onClick={() => setSettingsOpen(true)}>
              {EDITOR_TEXTS.settings}
            </Button>
          ) : null}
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
        notice={marked ? <AssistantMarkAlert /> : undefined}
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
      <ConfirmDialog
        open={converting !== null}
        onOpenChange={(open) => !open && setConverting(null)}
        variant="default"
        title={EDITOR_TEXTS.convertTitle}
        description={EDITOR_TEXTS.convertBody}
        confirmLabel={EDITOR_TEXTS.convertConfirm}
        pendingLabel={EDITOR_TEXTS.converting}
        onConfirm={() => (converting ? convert(converting) : undefined)}
        onCloseAutoFocus={focusTextOnClose}
      />
      {designedLimits ? (
        <InsertTableDialog
          open={tableDialog}
          onOpenChange={setTableDialog}
          limits={designedLimits}
          otherCells={otherCells}
          onInsert={({ columns, rows, headerRow }) => {
            setTableDialog(false);
            insertBlock(insertTable(emptyTable(columns, rows, headerRow, tableLook)));
          }}
          onCloseAutoFocus={focusTextOnClose}
        />
      ) : null}
      {imageDialog ? (
        <ImageLibraryDialog
          {...imageDialog}
          open={imageDialogOpen}
          onOpenChange={setImageDialogOpen}
          onChoose={chooseImage}
          onCloseAutoFocus={focusTextOnClose}
        />
      ) : null}
      {phone ? askClaude : null}
      <AlertDialog open={showConflict}>
        <AlertDialogContent onEscapeKeyDown={(event) => event.preventDefault()}>
          <AlertDialogHeader>
            <AlertDialogTitle>{EDITOR_TEXTS.conflictTitle}</AlertDialogTitle>
            <AlertDialogDescription>{EDITOR_TEXTS.conflictBody}</AlertDialogDescription>
          </AlertDialogHeader>
          <AlertDialogFooter>
            {designed ? <AlertDialogCancel onClick={() => setDetached(true)}>{EDITOR_TEXTS.seeMyText}</AlertDialogCancel> : null}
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
