"use client";

import { useQueryClient } from "@tanstack/react-query";
import {
  Ban,
  CheckCircle2,
  ChevronDown,
  CircleSlash,
  FilePenLine,
  FlaskConical,
  Hourglass,
  OctagonX,
  TriangleAlert,
  XCircle,
} from "lucide-react";
import Link from "next/link";
import { useRouter, useSearchParams } from "next/navigation";
import { useEffect, useRef, useState, type ReactNode } from "react";

import { DocumentTitle } from "@/components/shared/document-title";
import { DownloadButton } from "@/components/shared/download-button";
import { ErrorAlert } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { INVOICE_STATUS_BADGES } from "@/components/shared/invoice-badges";
import { RefusalMessage, useInvoiceRefusalFix } from "@/components/shared/invoice-refusal-fix";
import { NotFoundState } from "@/components/shared/not-found-state";
import { PageBreadcrumb } from "@/components/shared/page-breadcrumb";
import { PageHeader } from "@/components/shared/page-header";
import { PendingButton } from "@/components/shared/pending-button";
import { StatusBadge } from "@/components/shared/status-badge";
import { StillWaitingNotice } from "@/components/shared/still-waiting-notice";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import { Skeleton } from "@/components/ui/skeleton";
import { useActiveCompany, useCan, useIsOwner } from "@/lib/account/active-company-context";
import { errorMessage, isApiError, isHandledByTheShell, isTimeoutOrBusy } from "@/lib/api/api-error";
import { formatCalendarDate, formatDateTime, formatDocument } from "@/lib/formatters";
import { notify } from "@/lib/notify";
import { usePageError } from "@/lib/page-hold";
import {
  isUnsentAfterSaleChange,
  unsentNoteText,
  downloadInvoiceFile,
  invoiceKeys,
  issueStatusOf,
  type Invoice,
  type InvoiceIssueStatus,
} from "@/lib/records/invoices";
import { FISCAL_PROFILE_PATH } from "@/lib/routes";
import { useMediaQuery } from "@/lib/use-media-query";

import { useFutureDelivery } from "../api/future-delivery";
import { useInvoice, useRetryInvoice, useRetryRecipient } from "../api/invoices";
import { useSaleBuyer } from "../api/operations";
import { answerText, latestAnswerWith, refusedCancellation } from "../lib/invoice-answers";
import { correctionInForce, correctionsOf } from "../lib/invoice-corrections";
import {
  canHaveTicket,
  counterpartyOf,
  hasDanfe,
  hasReceivedPdf,
  hasReceivedXml,
  hasXml,
  invoiceHref,
  invoiceTitle,
  isIssued,
} from "../lib/invoice-view";
import { noteImportFields } from "../lib/note-import-fields";
import { canStartInputPurchase, canStartPurchase, isLinkingPurchase, livePurchaseOf } from "../lib/note-purchase";
import { OPERATION_SEE_LABELS } from "../lib/labels";
import { isForbidden, isNotFound } from "../lib/page-errors";
import { CancelInvoiceDialog } from "./cancel-invoice-dialog";
import { CorrectInvoiceDialog, CORRECT_TEXTS } from "./correct-invoice-dialog";
import { InvoiceDirectionBadge, InvoiceSituation, NoteMarkBadges } from "./fiscal-badges";
import { createLabel, type CategoryPickerProps } from "./duplicatas-dialog";
import {
  DuplicatasSection,
  TITLE_LINK_ID,
  canCreateFromDuplicatas,
  useCanCreateTitle,
} from "./duplicatas-section";
import { LinkTicketDialog } from "./link-ticket-dialog";
import { useInvoiceDownloads } from "./invoice-actions";
import { VOIDINGS_PATH } from "./fiscal-section-nav";
import { InvoiceCorrections } from "./invoice-corrections";
import { InvoiceFacts, InvoiceFiles, LINK_VALUE_ID, SefazAnswers } from "./invoice-details";
import { useOperationTarget, useReadablePurchases } from "./operation-link";
import { AlertButton, ErrorNotice, FilesDoNotChangeText, REFRESH_LABEL, SectionHeading } from "./page-parts";
import { ReceivedNoteNotices } from "./received-note-notices";
import { RemoveInvoiceDialog } from "./remove-invoice-dialog";
import { StatusBlock } from "./status-block";
import { TIE_TICKET_TEXTS, TieTicketDialog, UntieTicketDialog } from "./tie-ticket-dialog";
import { VOID_TEXTS, VoidNumbersDialog, useCompanyHasCpf } from "./void-numbers-dialog";
import { TextLink } from "@/components/shared/text-link";

const LIST_PATH = "/fiscal/notas";
const TRAIL = [{ label: "Notas", href: LIST_PATH }] as const;

export const INVOICE_TEXTS = {
  more: "Mais ações",
  retry: "Reenviar nota",
  retrying: "Reenviando…",
  another: "Emitir outra nota",
  danfe: "Baixar DANFE (PDF)",
  xml: "Baixar XML",
  pdf: "Baixar PDF",
  cancel: "Cancelar nota",
  edit: "Editar",
  remove: "Remover nota",
  changeTicket: "Trocar ticket",
  options: "O que fazer com esta nota",
  newPurchase: "Registrar compra de grão a partir da nota",
  newInputPurchase: "Registrar compra de insumos a partir da nota",
  linkPurchase: "Ligar a uma compra já registrada",
  newContract: "Abrir contrato com os dados da nota",
  ifGrain:
    "Se for grão, confira se esta venda ainda não tem contrato e crie um novo agora. Registre a compra de cada carga quando ela chegar.",
  ifSupplies: "Se for insumo, registre a compra de insumos.",
  linking: "Ligando a nota…",
  notLinked: "A nota ainda não está ligada à compra.",
  linkInEdit: "Para ligar agora, use Editar.",
  purchaseLinked: "Nota ligada à compra.",
  history: "Ver histórico",
  historyLink: "Ver o histórico desta nota",
  howToFix: "Como corrigir",
  sefaz: "A SEFAZ",
  received: "Nota recebida: a companhia guarda os arquivos e os dados.",
  homologation: "Nota de teste: foi emitida em homologação e não tem valor fiscal.",
  processing:
    "A nota foi enviada e a SEFAZ ainda não respondeu. O sistema consulta a SEFAZ sozinho a cada 5 minutos.",
  whereToFix: "Onde corrigir:",
  corrected: "Com carta de correção",
  voidings: "Ver as inutilizações",
  voidable:
    "Se esta nota não vai mais ser enviada, inutilize o número dela na SEFAZ.",
  correctable:
    "Para um erro que não muda valores nem quem é o emitente ou o destinatário, envie uma carta de correção.",
  authorizedToast: "Nota autorizada.",
  resentToast: "Nota reenviada. Aguardando a SEFAZ.",
  refusedAgain: "A SEFAZ recusou a nota de novo.",
  unsentAgain: "A venda mudou de novo, e a nota não foi enviada.",
  unknown: "Não sabemos se a nota foi enviada. Atualize a página antes de tentar de novo.",
} as const;

const HOW_TO_FIX_UNSENT =
  "Confira a venda e reenvie a nota. Ela sai com o mesmo número, com os dados de agora da venda, e a regra fiscal é escolhida de novo.";

const HOW_TO_FIX: Readonly<Record<InvoiceIssueStatus | "received", string>> = {
  processing: "Aguarde a resposta da SEFAZ. Se demorar, use Atualizar.",
  authorized:
    "Uma nota autorizada não muda. Se os dados estão errados, cancele a nota e emita outra pela venda. A SEFAZ só aceita o cancelamento dentro do prazo dela.",
  rejected:
    "Corrija o que a SEFAZ apontou, onde estiver o erro, e reenvie. A nota sai com o mesmo número, e a regra fiscal é escolhida de novo.",
  denied: "Uma nota denegada não pode ser corrigida nem reenviada. Fale com o seu contador antes de emitir outra.",
  canceled: "Nada a corrigir. A venda pode receber uma nova nota.",
  voided: "Nada a corrigir. O número não pode mais ser usado, e a venda pode receber uma nova nota.",
  received: "Para mudar o vínculo ou os dados digitados, use Editar.",
};

type Refusal = { message: string; code: string };

function InvoiceSkeleton() {
  return (
    <div role="status" aria-busy="true" className="flex flex-col gap-6">
      <span className="sr-only">Carregando…</span>
      <Skeleton className="h-28" />
      <div className="flex flex-col gap-3">
        {Array.from({ length: 6 }, (_, index) => (
          <Skeleton key={index} className="h-6" />
        ))}
      </div>
      <Skeleton className="h-32" />
    </div>
  );
}

function descriptionOf(invoice: Invoice): string {
  const parts = [
    invoice.series ? `Série ${invoice.series}` : null,
    counterpartyOf(invoice).name,
    formatCalendarDate(invoice.issued_on),
  ];
  return parts.filter(Boolean).join(" · ");
}

function useWhereToFix(buyerId: string | null): { label: string; href: string }[] {
  const canReadPartners = useCan("partner:read");
  const canReadRules = useCan("tax_rule:read");
  const canReadProductTaxes = useCan("product_tax:read");
  const isOwner = useIsOwner();
  return [
    ...(canReadPartners && buyerId ? [{ label: "Cadastro do cliente", href: `/parceiros/${buyerId}` }] : []),
    ...(canReadRules ? [{ label: "Regras fiscais", href: "/fiscal/regras" }] : []),
    ...(canReadProductTaxes ? [{ label: "Dados fiscais dos produtos", href: "/fiscal/produtos" }] : []),
    ...(isOwner ? [{ label: "Perfil fiscal", href: FISCAL_PROFILE_PATH }] : []),
  ];
}

function InvoiceDetail({ id, renderCategory }: { id: string; renderCategory: (props: CategoryPickerProps) => ReactNode }) {
  const router = useRouter();
  const queryClient = useQueryClient();
  const isPhone = !useMediaQuery("(min-width: 768px)", true);
  const canCreate = useCan("invoice:create");
  const canUpdate = useCan("invoice:update");
  const canDelete = useCan("invoice:delete");
  const canSeeHistory = useCan("change_record:read");
  const canReadTickets = useCan("ticket:read");
  const canReadSales = useCan("sale:read");
  const readablePurchases = useReadablePurchases();
  const canCreatePurchase = useCan("purchase:create");
  const canCreateInputPurchase = useCan("input_purchase:create");
  const canCreateContract = useCan("contract:create");
  const isGrainMerchant = useActiveCompany()?.company.kind === "grain_merchant";
  const { query, timedOut, restartWait } = useInvoice(id);
  const queryError = usePageError(query);
  const invoice = query.data;
  const mayOpenContract =
    invoice !== undefined &&
    isGrainMerchant &&
    canCreateContract &&
    canCreatePurchase &&
    !noteImportFields(invoice).isEntry &&
    canStartPurchase(invoice, readablePurchases);
  const { sale: futureSale } = useFutureDelivery(id, { enabled: mayOpenContract });
  const retry = useRetryInvoice(id);
  const retryRecipient = useRetryRecipient(invoice);
  const operationTarget = useOperationTarget();
  const statusHeading = useRef<HTMLHeadingElement>(null);
  const [refusal, setRefusal] = useState<Refusal | null>(null);
  const [unknown, setUnknown] = useState(false);
  const [conflict, setConflict] = useState<string | null>(null);
  const [announcement, setAnnouncement] = useState("");
  const [canceling, setCanceling] = useState(false);
  const [correcting, setCorrecting] = useState(false);
  const [voiding, setVoiding] = useState(false);
  const hasCpf = useCompanyHasCpf();
  const canceledRef = useRef(false);
  const cancelOpener = useRef<HTMLElement | null>(null);
  const moreTrigger = useRef<HTMLButtonElement>(null);
  const menuOpensDialog = useRef(false);
  const [removing, setRemoving] = useState(false);
  const [duplicatasOpen, setDuplicatasOpen] = useState(false);
  const [linkingTicket, setLinkingTicket] = useState(false);
  const [tyingTicket, setTyingTicket] = useState(false);
  const [untying, setUntying] = useState({ open: false, code: "" });
  const pendingFocus = useRef<string | null>(null);
  const mayCreateTitle = useCanCreateTitle();
  const linked = Boolean(invoice?.operation_id);
  const generatedTitle = invoice ? noteImportFields(invoice).title !== null : false;
  useEffect(() => {
    const wanted = pendingFocus.current;
    if (!wanted) return;
    if (wanted === LINK_VALUE_ID && !linked) return;
    if (wanted === TITLE_LINK_ID && !generatedTitle) return;
    const target = document.getElementById(wanted);
    if (!target) return;
    (target.querySelector<HTMLElement>("a") ?? target).focus();
    pendingFocus.current = null;
  }, [linked, generatedTitle]);
  const partnerRegistered = useSearchParams().get("parceiro") !== null;
  useEffect(() => {
    if (!partnerRegistered) return;
    router.replace(`${LIST_PATH}/${id}`);
    void queryClient.invalidateQueries({ queryKey: invoiceKeys.detail(id) });
    queueMicrotask(() => setAnnouncement("Parceiro cadastrado."));
  }, [partnerRegistered, id, router, queryClient]);
  const isOwner = useIsOwner();
  const [watched, setWatched] = useState<InvoiceIssueStatus | null>(null);
  const status = invoice ? issueStatusOf(invoice) : null;
  const saleId = invoice?.operation === "sale" ? invoice.operation_id : null;
  const buyer = useSaleBuyer(saleId, { enabled: status === "rejected" });
  const fixFor = useInvoiceRefusalFix(buyer.data ?? null, (href, text) => <TextLink href={href}>{text}</TextLink>);
  const whereToFix = useWhereToFix(buyer.data?.id ?? null);
  const downloads = useInvoiceDownloads({ id, access_key: invoice?.access_key ?? null });

  if (invoice && status !== watched) {
    setWatched(status);
    if (watched === "processing" && status && status !== "processing") {
      setAnnouncement(`Situação da nota: ${INVOICE_STATUS_BADGES[status].label}.`);
    }
  }
  const linking = invoice ? isLinkingPurchase(invoice) : false;
  const [wasLinking, setWasLinking] = useState(false);
  if (linking !== wasLinking) {
    setWasLinking(linking);
    if (invoice && !linking && livePurchaseOf(invoice)) setAnnouncement(INVOICE_TEXTS.purchaseLinked);
  }

  if (query.isPending) {
    return (
      <div className="mx-auto w-full max-w-3xl">
        <PageHeader title="Nota" breadcrumb={<PageBreadcrumb trail={TRAIL} current="Nota" />} />
        <InvoiceSkeleton />
      </div>
    );
  }
  if (isForbidden(queryError)) return <ForbiddenState />;
  if (isNotFound(queryError)) return <NotFoundState listName="notas" listHref={LIST_PATH} />;
  if (!invoice) {
    return (
      <div className="mx-auto w-full max-w-3xl">
        <PageHeader title="Nota" breadcrumb={<PageBreadcrumb trail={TRAIL} current="Nota" />} />
        <ErrorAlert message={errorMessage(query.error)} onRetry={() => void query.refetch()} />
      </div>
    );
  }

  const issued = isIssued(invoice);
  const title = invoiceTitle(invoice);
  const purchase = livePurchaseOf(invoice);
  const target = operationTarget(purchase?.id ? { operation: purchase.operation, operation_id: purchase.id } : invoice);

  const openCancel = (opener: HTMLElement | null) => {
    canceledRef.current = false;
    cancelOpener.current = opener;
    setCanceling(true);
  };

  const refresh = () => {
    restartWait();
    setConflict(null);
    setUnknown(false);
    setRefusal(null);
    void query.refetch();
  };

  const refreshLink = () => {
    pendingFocus.current = LINK_VALUE_ID;
    refresh();
  };

  const refreshPurchaseLink = () => {
    refresh();
    document.getElementById(LINK_VALUE_ID)?.focus();
  };

  const runRetry = async (secondNote = false) => {
    if (retry.isPending) return;
    setRefusal(null);
    setUnknown(false);
    setConflict(null);
    try {
      const next = await retry.mutateAsync(secondNote);
      restartWait();
      const nextStatus = issueStatusOf(next);
      if (nextStatus === "authorized") notify.success(INVOICE_TEXTS.authorizedToast);
      else if (nextStatus === "processing") notify.success(INVOICE_TEXTS.resentToast);
      else {
        setAnnouncement(isUnsentAfterSaleChange(next) ? INVOICE_TEXTS.unsentAgain : INVOICE_TEXTS.refusedAgain);
        window.setTimeout(() => statusHeading.current?.focus(), 0);
      }
    } catch (error) {
      if (isHandledByTheShell(error)) return;
      if (!isApiError(error)) {
        notify.error(errorMessage(error));
        return;
      }
      if (isTimeoutOrBusy(error)) {
        setUnknown(true);
        notify.error(error.message);
      } else if (error.status === 0 || error.status === 502 || error.status === 504) setUnknown(true);
      else if (error.status === 409) setConflict(error.message);
      else if (error.status === 422 || error.status === 404) setRefusal({ message: error.message, code: error.code });
      else notify.error(error.message);
    }
  };

  const retryButton = (className?: string) => (
    <PendingButton
      type="button"
      pending={retry.isPending}
      pendingLabel={INVOICE_TEXTS.retrying}
      onClick={() => void runRetry()}
      className={className}
    >
      {INVOICE_TEXTS.retry}
    </PendingButton>
  );
  const refreshButton = (className?: string) => (
    <Button type="button" variant="outline" onClick={refresh} className={className}>
      {REFRESH_LABEL}
    </Button>
  );
  const xmlButton = (variant: "default" | "outline" = "outline", className?: string) => (
    <DownloadButton fetchFile={() => downloadInvoiceFile(invoice, "xml")} variant={variant} className={className}>
      {INVOICE_TEXTS.xml}
    </DownloadButton>
  );
  const danfeButton = (variant: "default" | "outline" = "outline", className?: string) => (
    <DownloadButton fetchFile={() => downloadInvoiceFile(invoice, "pdf")} variant={variant} className={className}>
      {INVOICE_TEXTS.danfe}
    </DownloadButton>
  );
  const pdfButton = (className?: string) => (
    <DownloadButton fetchFile={() => downloadInvoiceFile(invoice, "pdf")} className={className}>
      {INVOICE_TEXTS.pdf}
    </DownloadButton>
  );

  const suggestion = canUpdate || isOwner ? noteImportFields(invoice).linkSuggestion : null;
  const wide = "max-sm:w-full";
  let primary: ReactNode = null;
  let primaryKind: "danfe" | "xml" | "pdf" | null = null;
  if (issued) {
    if (status === "rejected" && canCreate && isPhone) primary = retryButton(wide);
    else if (status === "processing" && isPhone) primary = refreshButton(wide);
    else if (status === "authorized") {
      primary = danfeButton("default", wide);
      primaryKind = "danfe";
    }
  } else if (hasReceivedXml(invoice)) {
    primary = xmlButton("outline", wide);
    primaryKind = "xml";
  } else if (hasReceivedPdf(invoice)) {
    primary = pdfButton(wide);
    primaryKind = "pdf";
  }

  const menuDownloads = [
    ...(hasXml(invoice) && primaryKind !== "xml"
      ? [{ label: INVOICE_TEXTS.xml, run: downloads.xml.download }]
      : []),
    ...(hasDanfe(invoice) && primaryKind !== "danfe"
      ? [{ label: INVOICE_TEXTS.danfe, run: downloads.pdf.download }]
      : []),
    ...(hasReceivedPdf(invoice) && primaryKind === "xml"
      ? [{ label: INVOICE_TEXTS.pdf, run: downloads.pdf.download }]
      : []),
  ];
  const canCancel = issued && status === "authorized" && canUpdate;
  const canVoid = issued && status === "rejected" && canUpdate;
  const canEdit = !issued && canUpdate;
  const canRemove = !issued && canDelete;
  const canLinkTicket =
    canEdit &&
    isGrainMerchant &&
    canReadTickets &&
    canReadSales &&
    noteImportFields(invoice).companyRole === "issuer";
  const canTieTicket = canEdit && isGrainMerchant && canReadTickets && canHaveTicket(invoice);
  const canChooseTicket = canTieTicket && (purchase?.operation !== "input_purchase" || purchase.status === "reverted");
  const ticket = invoice.ticket;
  const hasEnd = canCancel || canEdit || canRemove;
  const duplicatasAction = !issued && mayCreateTitle && canCreateFromDuplicatas(invoice);
  const duplicatasLabel = `${createLabel(noteImportFields(invoice).companyRole === "issuer" ? "receivable" : "payable")} a partir das duplicatas`;
  const opensInputPurchase = canStartInputPurchase(invoice, readablePurchases);
  const isFree = isGrainMerchant ? canStartPurchase(invoice, readablePurchases) : opensInputPurchase;
  const newPurchaseHref =
    isGrainMerchant && isFree && canCreatePurchase && !noteImportFields(invoice).isEntry
      ? `/comercial/compras/nova?nota=${invoice.id}`
      : null;
  const newInputPurchaseHref =
    opensInputPurchase && canCreateInputPurchase ? `/financeiro/compras-de-insumos/nova?nota=${invoice.id}` : null;
  const newContractHref =
    mayOpenContract && futureSale?.kind === "invoice" && futureSale.company_role !== "issuer"
      ? `/comercial/contratos/novo?nota=${invoice.id}`
      : null;
  const linkPurchaseHref =
    isGrainMerchant && isFree && canUpdate && readablePurchases.purchase
      ? `${invoiceHref(invoice)}/editar?operacao=purchase`
      : null;
  const hasMenu =
    newPurchaseHref !== null ||
    newInputPurchaseHref !== null ||
    duplicatasAction ||
    menuDownloads.length > 0 ||
    Boolean(target?.href) ||
    canSeeHistory ||
    hasEnd;

  const menu = hasMenu ? (
    <DropdownMenu>
      <DropdownMenuTrigger asChild>
        <Button ref={moreTrigger} type="button" variant="outline" className={wide}>
          {INVOICE_TEXTS.more}
          <ChevronDown aria-hidden="true" />
        </Button>
      </DropdownMenuTrigger>
      <DropdownMenuContent
        align="end"
        className="w-auto min-w-48"
        onCloseAutoFocus={(event) => {
          if (!menuOpensDialog.current) return;
          menuOpensDialog.current = false;
          event.preventDefault();
        }}
      >
        {newPurchaseHref ? (
          <DropdownMenuItem asChild className="max-md:min-h-11">
            <Link href={newPurchaseHref}>{INVOICE_TEXTS.newPurchase}</Link>
          </DropdownMenuItem>
        ) : null}
        {newInputPurchaseHref ? (
          <DropdownMenuItem asChild className="max-md:min-h-11">
            <Link href={newInputPurchaseHref}>{INVOICE_TEXTS.newInputPurchase}</Link>
          </DropdownMenuItem>
        ) : null}
        {newContractHref ? (
          <DropdownMenuItem asChild className="max-md:min-h-11">
            <Link href={newContractHref}>{INVOICE_TEXTS.newContract}</Link>
          </DropdownMenuItem>
        ) : null}
        {menuDownloads.map((item) => (
          <DropdownMenuItem
            key={item.label}
            disabled={downloads.pending}
            onSelect={() => void item.run()}
            className="max-md:min-h-11"
          >
            {item.label}
          </DropdownMenuItem>
        ))}
        {target?.href ? (
          <DropdownMenuItem asChild className="max-md:min-h-11">
            <Link href={target.href}>{OPERATION_SEE_LABELS[purchase ? "purchase" : target.operation]}</Link>
          </DropdownMenuItem>
        ) : null}
        {canSeeHistory ? (
          <DropdownMenuItem asChild className="max-md:min-h-11">
            <Link href={`/auditoria/alteracoes?entidade=invoice&registro=${invoice.id}`}>{INVOICE_TEXTS.history}</Link>
          </DropdownMenuItem>
        ) : null}
        {duplicatasAction ? (
          <DropdownMenuItem
            onSelect={() => {
              menuOpensDialog.current = true;
              setDuplicatasOpen(true);
            }}
            className="max-md:min-h-11"
          >
            {duplicatasLabel}
          </DropdownMenuItem>
        ) : null}
        {hasEnd ? <DropdownMenuSeparator /> : null}
        {canCancel ? (
          <DropdownMenuItem
            onSelect={() => {
              menuOpensDialog.current = true;
              setCorrecting(true);
            }}
            className="max-md:min-h-11"
          >
            {CORRECT_TEXTS.confirm}
          </DropdownMenuItem>
        ) : null}
        {canCancel ? (
          <DropdownMenuItem
            variant="destructive"
            onSelect={() => {
              menuOpensDialog.current = true;
              openCancel(moreTrigger.current);
            }}
            className="max-md:min-h-11"
          >
            {INVOICE_TEXTS.cancel}
          </DropdownMenuItem>
        ) : null}
        {canEdit ? (
          <DropdownMenuItem asChild className="max-md:min-h-11">
            <Link href={`${invoiceHref(invoice)}/editar`}>{INVOICE_TEXTS.edit}</Link>
          </DropdownMenuItem>
        ) : null}
        {canTieTicket && ticket ? (
          <>
            {canChooseTicket ? (
              <DropdownMenuItem
                onSelect={() => {
                  menuOpensDialog.current = true;
                  setTyingTicket(true);
                }}
                className="max-md:min-h-11"
              >
                {INVOICE_TEXTS.changeTicket}
              </DropdownMenuItem>
            ) : null}
            <DropdownMenuItem
              onSelect={() => {
                menuOpensDialog.current = true;
                setUntying({ open: true, code: ticket.code });
              }}
              className="max-md:min-h-11"
            >
              {TIE_TICKET_TEXTS.untie}
            </DropdownMenuItem>
          </>
        ) : null}
        {canRemove ? (
          <DropdownMenuItem
            variant="destructive"
            onSelect={() => {
              menuOpensDialog.current = true;
              setRemoving(true);
            }}
            className="max-md:min-h-11"
          >
            {INVOICE_TEXTS.remove}
          </DropdownMenuItem>
        ) : null}
      </DropdownMenuContent>
    </DropdownMenu>
  ) : null;

  const unsent = isUnsentAfterSaleChange(invoice);
  const rejectedAnswer = latestAnswerWith(invoice, "rejected");
  const deniedAnswer = latestAnswerWith(invoice, "denied");
  const authorization = latestAnswerWith(invoice, "authorized");
  const cancellation = invoice.issue?.cancellation ?? null;
  const refusedCancel = status === "authorized" ? refusedCancellation(invoice) : null;

  const refusalAlert = refusal ? (
    <ErrorNotice message={<RefusalMessage code={refusal.code} message={refusal.message} />} className="text-left">
      {refusal.code === "invoice_not_rejected" ? (
        <AlertButton onClick={refresh}>{REFRESH_LABEL}</AlertButton>
      ) : refusal.code === "sale_has_outside_note" ? (
        <AlertButton
          onClick={() => {
            statusHeading.current?.focus();
            void runRetry(true);
          }}
        >
          {INVOICE_TEXTS.another}
        </AlertButton>
      ) : (
        fixFor(refusal.code, refusal.message)
      )}
    </ErrorNotice>
  ) : null;

  const statusBlock = (() => {
    switch (status) {
      case "processing":
        return (
          <StatusBlock variant="info" icon={Hourglass} title={INVOICE_STATUS_BADGES.processing.label} headingRef={statusHeading}>
            <p>{INVOICE_TEXTS.processing}</p>
            {refreshButton("text-foreground max-md:w-full")}
          </StatusBlock>
        );
      case "authorized":
        return (
          <StatusBlock variant="success" icon={CheckCircle2} title={INVOICE_STATUS_BADGES.authorized.label} headingRef={statusHeading}>
            <p>
              {`A SEFAZ autorizou a nota em ${formatDateTime(authorization?.answered_at)}. Protocolo ${authorization?.reference ?? "—"}.`}
            </p>
            <div className="flex w-full flex-col gap-2 text-foreground sm:flex-row">
              {danfeButton("outline", wide)}
              {xmlButton("outline", wide)}
            </div>
          </StatusBlock>
        );
      case "rejected":
        return (
          <StatusBlock variant="destructive" icon={XCircle} title={INVOICE_STATUS_BADGES.rejected.label} headingRef={statusHeading}>
            {unsent ? (
              <>
                <p>{unsentNoteText(invoice.number)}</p>
                {target?.href ? <TextLink href={target.href}>{OPERATION_SEE_LABELS[target.operation]}</TextLink> : null}
              </>
            ) : (
              <>
                <p>{`A SEFAZ recusou a nota: ${answerText(rejectedAnswer)}.`}</p>
                <p>{`O número ${invoice.number} continua reservado para esta nota. Corrija o que a SEFAZ apontou e reenvie.`}</p>
              </>
            )}
            {refusalAlert}
            {!unsent && whereToFix.length > 0 ? (
              <div>
                <p className="mb-1">{INVOICE_TEXTS.whereToFix}</p>
                <ul className="flex flex-col gap-1 pl-5 list-disc">
                  {whereToFix.map((link) => (
                    <li key={link.href}>
                      <TextLink href={link.href}>{link.label}</TextLink>
                    </li>
                  ))}
                </ul>
              </div>
            ) : null}
            {retryRecipient && refusal?.code !== "recipient_document_removed" ? (
              <>
                {retryRecipient.unit_name === invoice.recipient_unit_name ? null : (
                  <p>{`A nota rejeitada era para ${invoice.recipient_unit_name}. O reenvio vai para outro CNPJ do cliente.`}</p>
                )}
                <p>
                  {`Para: ${[retryRecipient.unit_name, formatDocument(retryRecipient.document)].filter(Boolean).join(" · ")}`}
                </p>
              </>
            ) : null}
            {canCreate ? retryButton(wide) : null}
          </StatusBlock>
        );
      case "denied":
        return (
          <StatusBlock variant="destructive" icon={OctagonX} title={INVOICE_STATUS_BADGES.denied.label} headingRef={statusHeading}>
            <p>
              {`A SEFAZ denegou a nota: ${answerText(deniedAnswer)}. Esta nota não pode ser enviada de novo, e o número ${invoice.number} não volta. Fale com o seu contador.`}
            </p>
          </StatusBlock>
        );
      case "canceled":
        return (
          <StatusBlock variant="default" icon={Ban} title={INVOICE_STATUS_BADGES.canceled.label} headingRef={statusHeading}>
            <p>
              {`A nota foi cancelada em ${formatDateTime(cancellation?.canceled_at)}. Motivo: ${cancellation?.reason ?? "—"}. Protocolo do cancelamento ${cancellation?.protocol ?? "—"}.`}
            </p>
          </StatusBlock>
        );
      case "voided":
        return (
          <StatusBlock variant="default" icon={CircleSlash} title={INVOICE_STATUS_BADGES.voided.label} headingRef={statusHeading}>
            <p>{`O número ${invoice.number} foi inutilizado na SEFAZ. Esta nota não pode mais ser reenviada.`}</p>
            <TextLink href={VOIDINGS_PATH}>{INVOICE_TEXTS.voidings}</TextLink>
          </StatusBlock>
        );
      default:
        return null;
    }
  })();

  const linkNote = linking ? (
    <span className="mt-1 flex flex-col items-start gap-2">
      <span role="status" className="text-muted-foreground">
        {!timedOut
          ? INVOICE_TEXTS.linking
          : canUpdate && purchase?.id
            ? `${INVOICE_TEXTS.notLinked} ${INVOICE_TEXTS.linkInEdit}`
            : INVOICE_TEXTS.notLinked}
      </span>
      {timedOut ? (
        <Button
          type="button"
          variant="outline"
          size="sm"
          onClick={refreshPurchaseLink}
          className="max-md:h-11 max-sm:w-full"
        >
          {REFRESH_LABEL}
        </Button>
      ) : null}
    </span>
  ) : null;

  const option = `${wide} max-sm:h-auto max-sm:min-h-12 max-sm:whitespace-normal`;
  const options =
    isFree && (newPurchaseHref || newInputPurchaseHref || duplicatasAction || linkPurchaseHref) ? (
      <section aria-labelledby="o-que-fazer" className="flex flex-col gap-3">
        <SectionHeading id="o-que-fazer">{INVOICE_TEXTS.options}</SectionHeading>
        {newContractHref ? (
          <p className="text-sm text-muted-foreground">
            {newInputPurchaseHref ? `${INVOICE_TEXTS.ifGrain} ${INVOICE_TEXTS.ifSupplies}` : INVOICE_TEXTS.ifGrain}
          </p>
        ) : null}
        <div className="flex flex-col flex-wrap gap-2 sm:flex-row sm:items-center">
          {newPurchaseHref ? (
            <Button asChild className={option}>
              <Link href={newPurchaseHref}>{INVOICE_TEXTS.newPurchase}</Link>
            </Button>
          ) : null}
          {newInputPurchaseHref ? (
            <Button asChild variant={newPurchaseHref ? "outline" : "default"} className={option}>
              <Link href={newInputPurchaseHref}>{INVOICE_TEXTS.newInputPurchase}</Link>
            </Button>
          ) : null}
          {duplicatasAction ? (
            <Button type="button" variant="outline" onClick={() => setDuplicatasOpen(true)} className={option}>
              {duplicatasLabel}
            </Button>
          ) : null}
          {linkPurchaseHref ? (
            <Button asChild variant="outline" className={option}>
              <Link href={linkPurchaseHref}>{INVOICE_TEXTS.linkPurchase}</Link>
            </Button>
          ) : null}
          {newContractHref ? (
            <Button asChild variant="outline" className={option}>
              <Link href={newContractHref}>{INVOICE_TEXTS.newContract}</Link>
            </Button>
          ) : null}
        </div>
      </section>
    ) : null;

  const howToFixKey = issued ? status : "received";
  const howToFixActions: ReactNode[] = [];
  if (status === "processing" && issued) howToFixActions.push(refreshButton(wide));
  if (status === "authorized" && canCancel) {
    howToFixActions.push(
      <Button key="correct" type="button" variant="outline" onClick={() => setCorrecting(true)} className={wide}>
        {CORRECT_TEXTS.confirm}
      </Button>,
      <Button
        key="cancel"
        type="button"
        variant="outline"
        onClick={(event) => openCancel(event.currentTarget)}
        className={wide}
      >
        {INVOICE_TEXTS.cancel}
      </Button>,
    );
  }
  if (status === "rejected" && canCreate) howToFixActions.push(retryButton(wide));
  if (canVoid && !hasCpf) {
    howToFixActions.push(
      <Button key="void" type="button" variant="outline" onClick={() => setVoiding(true)} className={wide}>
        {VOID_TEXTS.titleOfNote}
      </Button>,
    );
  }
  if ((status === "canceled" || status === "voided") && target?.href) {
    howToFixActions.push(
      <TextLink key="sale" href={target.href} className="max-md:py-3">
        {OPERATION_SEE_LABELS[target.operation]}
      </TextLink>,
    );
  }
  if (!issued && canEdit) {
    howToFixActions.push(
      <Button key="edit" asChild variant="outline" className={wide}>
        <Link href={`${invoiceHref(invoice)}/editar`}>{INVOICE_TEXTS.edit}</Link>
      </Button>,
    );
  }
  if (!issued && canRemove) {
    howToFixActions.push(
      <Button key="remove" type="button" variant="outline" onClick={() => setRemoving(true)} className={`border-destructive text-destructive hover:text-destructive ${wide}`}>
        {INVOICE_TEXTS.remove}
      </Button>,
    );
  }

  return (
    <div className="mx-auto flex w-full max-w-3xl flex-col gap-8">
      <DocumentTitle title={title} />
      <PageHeader
        title={title}
        className="pb-0"
        breadcrumb={<PageBreadcrumb trail={TRAIL} current={title} />}
        badges={
          <>
            <InvoiceDirectionBadge direction={invoice.direction} />
            {issued ? <InvoiceSituation invoice={invoice} /> : null}
            {correctionInForce(correctionsOf(invoice)) ? (
              <StatusBadge variant="outline" icon={FilePenLine} label={INVOICE_TEXTS.corrected} />
            ) : null}
            <NoteMarkBadges invoice={invoice} />
          </>
        }
        description={descriptionOf(invoice)}
        actions={menu}
        primaryAction={primary ? <div className="flex flex-col">{primary}</div> : null}
      />
      {issued ? (
        <div className="flex flex-col gap-3">
          {statusBlock}
          {refusedCancel ? (
            <Alert variant="warning" role="status">
              <TriangleAlert aria-hidden="true" />
              <AlertDescription>
                {`A SEFAZ não aceitou o cancelamento em ${formatDateTime(refusedCancel.answered_at)}: ${refusedCancel.message}. A nota continua autorizada.`}
              </AlertDescription>
            </Alert>
          ) : null}
          {invoice.issue?.environment === "homologation" ? (
            <Alert variant="warning" role="note">
              <FlaskConical aria-hidden="true" />
              <AlertDescription>{INVOICE_TEXTS.homologation}</AlertDescription>
            </Alert>
          ) : null}
          {status === "processing" && timedOut ? (
            <StillWaitingNotice who={INVOICE_TEXTS.sefaz} onRefresh={refresh} />
          ) : null}
          {unknown ? (
            <ErrorNotice message={INVOICE_TEXTS.unknown}>
              <AlertButton onClick={refresh}>{REFRESH_LABEL}</AlertButton>
            </ErrorNotice>
          ) : null}
          {conflict ? (
            <ErrorNotice message={conflict}>
              <AlertButton onClick={refresh}>{REFRESH_LABEL}</AlertButton>
            </ErrorNotice>
          ) : null}
        </div>
      ) : (
        <div className="flex flex-col gap-3">
          <p className="text-muted-foreground">{INVOICE_TEXTS.received}</p>
          <ReceivedNoteNotices
            invoice={invoice}
            byValue={suggestion}
            onLinked={() => pendingFocus.current = LINK_VALUE_ID}
            onRefresh={refreshLink}
          />
        </div>
      )}
      <section aria-labelledby="a-nota" className="flex flex-col gap-4">
        <SectionHeading id="a-nota">A nota</SectionHeading>
        <InvoiceFacts
          invoice={invoice}
          linkNote={linkNote}
          onLinkTicket={canLinkTicket && !linked ? () => setLinkingTicket(true) : undefined}
          onTieTicket={canChooseTicket ? () => setTyingTicket(true) : undefined}
        />
      </section>
      {options}
      <DuplicatasSection
        invoice={invoice}
        showAction={duplicatasAction && !isFree}
        open={duplicatasOpen}
        onOpenChange={setDuplicatasOpen}
        renderCategory={renderCategory}
        onChanged={refresh}
        onCreated={() => pendingFocus.current = TITLE_LINK_ID}
      />
      {issued ? <SefazAnswers invoice={invoice} /> : null}
      <InvoiceCorrections invoice={invoice} />
      <InvoiceFiles invoice={invoice} />
      {howToFixKey ? (
        <section aria-labelledby="como-corrigir" className="flex flex-col gap-3">
          <SectionHeading id="como-corrigir">{INVOICE_TEXTS.howToFix}</SectionHeading>
          <p className="max-w-prose">
            {unsent ? HOW_TO_FIX_UNSENT : HOW_TO_FIX[howToFixKey]}
            {issued ? null : (
              <>
                {" "}
                <FilesDoNotChangeText invoice={invoice} />
              </>
            )}
          </p>
          {canCancel ? <p className="max-w-prose">{INVOICE_TEXTS.correctable}</p> : null}
          {canVoid ? <p className="max-w-prose">{hasCpf ? VOID_TEXTS.needsCnpj : INVOICE_TEXTS.voidable}</p> : null}
          {howToFixActions.length > 0 ? (
            <div className="flex flex-col flex-wrap gap-2 sm:flex-row sm:items-center">{howToFixActions}</div>
          ) : null}
        </section>
      ) : null}
      {canSeeHistory ? (
        <TextLink
          href={`/auditoria/alteracoes?entidade=invoice&registro=${invoice.id}`}
          className="self-start max-md:py-3"
        >
          {INVOICE_TEXTS.historyLink}
        </TextLink>
      ) : null}
      <p role="status" className="sr-only">
        {announcement}
      </p>
      <span role="status" className="sr-only">
        {downloads.status}
      </span>
      {issued ? (
        <CancelInvoiceDialog
          invoiceId={invoice.id}
          number={invoice.number}
          sale={target?.operation === "sale" ? target : null}
          open={canceling}
          onOpenChange={(open) => {
            setCanceling(open);
          }}
          onChanged={() => {
            void queryClient.invalidateQueries({ queryKey: invoiceKeys.lists() });
            void query.refetch();
          }}
          onCanceled={() => {
            canceledRef.current = true;
          }}
          onCloseAutoFocus={(event) => {
            const opener = cancelOpener.current;
            const done = canceledRef.current;
            cancelOpener.current = null;
            canceledRef.current = false;
            if (opener?.isConnected) {
              event.preventDefault();
              opener.focus();
            } else if (done) {
              event.preventDefault();
              statusHeading.current?.focus();
            }
          }}
        />
      ) : null}
      {issued ? (
        <CorrectInvoiceDialog
          invoice={invoice}
          open={correcting}
          onOpenChange={setCorrecting}
          onChanged={() => void query.refetch()}
        />
      ) : null}
      {issued ? (
        <VoidNumbersDialog
          note={invoice}
          open={voiding}
          onOpenChange={setVoiding}
          onCloseAutoFocus={(event) => {
            if (canVoid) return;
            event.preventDefault();
            statusHeading.current?.focus();
          }}
        />
      ) : null}
      {canLinkTicket ? (
        <LinkTicketDialog
          invoice={invoice}
          open={linkingTicket}
          onOpenChange={setLinkingTicket}
          onRefresh={refreshLink}
        />
      ) : null}
      {canTieTicket ? (
        <>
          <TieTicketDialog
            invoice={invoice}
            open={tyingTicket}
            onOpenChange={setTyingTicket}
            onRefresh={refresh}
          />
          <UntieTicketDialog
            invoice={invoice}
            code={untying.code}
            open={untying.open}
            onOpenChange={(open) => setUntying((was) => ({ ...was, open }))}
            onRefresh={refresh}
          />
        </>
      ) : null}
      <RemoveInvoiceDialog
        invoice={canRemove ? invoice : null}
        open={removing}
        onOpenChange={setRemoving}
        onRemoved={() => router.push(LIST_PATH)}
        onRefresh={refresh}
      />
    </div>
  );
}

export function InvoicePage({
  id,
  renderCategory = () => null,
}: {
  id: string;
  renderCategory?: (props: CategoryPickerProps) => ReactNode;
}) {
  const canRead = useCan("invoice:read");
  return canRead ? <InvoiceDetail id={id} renderCategory={renderCategory} /> : <ForbiddenState />;
}
