"use client";

import { CheckCircle2, Clock, Info, Store, TriangleAlert, XCircle } from "lucide-react";
import Link from "next/link";
import { useQueryClient } from "@tanstack/react-query";
import { parseAsString, useQueryState } from "nuqs";
import { useCallback, useEffect, useRef, useState } from "react";

import { LinkedText } from "@/components/shared/external-link";
import { DocumentTitle } from "@/components/shared/document-title";
import { EmptyState } from "@/components/shared/empty-state";
import { ErrorAlert } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { EmptyValue, Money } from "@/components/shared/formatted-values";
import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { NotFoundState } from "@/components/shared/not-found-state";
import { PageBreadcrumb } from "@/components/shared/page-breadcrumb";
import { PageHeader } from "@/components/shared/page-header";
import { WarningNote } from "@/components/shared/warning-note";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import { Table, TableBody, TableCaption, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { useCan } from "@/lib/account/active-company-context";
import { errorMessage, isApiError } from "@/lib/api/api-error";
import { formatCalendarDate, formatMoney } from "@/lib/formatters";
import { notify } from "@/lib/notify";
import { usePageError } from "@/lib/page-hold";
import { useMediaQuery } from "@/lib/use-media-query";

import {
  useProcurementSettings,
  useRequestAwaitingExpense,
  useUnmark,
  type ProcurementSettings,
  type PurchaseRequest,
  type Quote,
} from "../api/purchase-requests";
import { purchaseRequestKeys } from "../api/keys";
import { overApprovalText } from "@/lib/expense-preset";

import { approvalFromOf, freePurchase, needsApproval, requestNeedsApproval, rulesFor, skippedApprovalFrom } from "../lib/approval";
import { expenseState } from "../lib/expense";
import { chosenText, hasQuotes, lowestAnnouncement, perUnit, quantityText } from "../lib/labels";
import { REQUESTS_PATH, editRequestHref, historyHref, productHref, taskHref, taskText } from "../lib/paths";
import { lockedLine, statusBlock, type BlockVariant } from "../lib/status-block";
import { ActionsMenu, type MenuEntry } from "@/components/shared/actions-menu";
import { ApprovalDialog } from "./approval-dialog";
import type { RenderCategory } from "./bill-fields";
import { CancelRequestDialog, UndoDialog } from "./cancel-and-undo-dialogs";
import { ChooseBuyDialog, type BuyFace } from "./choose-buy-dialog";
import { MarkDialog } from "./mark-dialog";
import { QuoteDialog, RemoveQuoteDialog } from "./quote-dialog";
import { QuoteFacts, hasOwnTerms } from "./quote-facts";
import { QuoteSheet } from "./quote-sheet";
import { RequestExpense } from "./request-expense";
import { ChoiceMark, ChosenBadge, ExpenseBadge, LowestBadge, RequestStatusBadge } from "./request-badges";
import { TextLink } from "@/components/shared/text-link";

type Opened =
  | { kind: "quote"; quote: Quote | null }
  | { kind: "remove"; quote: Quote }
  | { kind: "files"; quote: Quote }
  | { kind: "mark"; quote: Quote }
  | { kind: "buy"; face: BuyFace; quote: Quote | null; approvalFrom?: number | null }
  | { kind: "approval"; approve: boolean }
  | { kind: "cancel" }
  | { kind: "undo"; step: "choice" | "buy" };

const BLOCK_ICON: Record<BlockVariant, typeof Info> = {
  default: Info,
  info: Store,
  warning: Clock,
  success: CheckCircle2,
};

const EDITABLE_QUOTES = ["quoting", "rejected"];

function usePermissions() {
  return {
    seePrices: useCan("quote:read"),
    quoteCreate: useCan("quote:create"),
    quoteUpdate: useCan("quote:update"),
    quoteDelete: useCan("quote:delete"),
    approve: useCan("purchase_approval:create"),
    edit: useCan("purchase_request:update"),
    cancel: useCan("purchase_request:delete"),
    history: useCan("change_record:read"),
    product: useCan("product:read"),
    task: useCan("task:read"),
  };
}

type Permissions = ReturnType<typeof usePermissions>;

function blockButtons(
  request: PurchaseRequest,
  can: Permissions,
  settings: ProcurementSettings | undefined,
  open: (opened: Opened) => void,
  placement: "block" | "header",
) {
  const purchase = settings ? freePurchase(settings) : null;
  const full = placement === "header" ? "h-11 w-full" : "";
  const addQuote = can.quoteCreate ? (
    <Button key="add" type="button" className={full} onClick={() => open({ kind: "quote", quote: null })}>
      Adicionar cotação
    </Button>
  ) : null;
  const free =
    can.quoteUpdate && purchase && !hasQuotes(request) ? (
      <Button
        key="free"
        type="button"
        variant={addQuote ? "outline" : "default"}
        className={full}
        onClick={() => open({ kind: "buy", face: purchase.face, quote: null, approvalFrom: purchase.approvalFrom })}
      >
        {purchase.label}
      </Button>
    ) : null;
  switch (request.status) {
    case "waiting":
    case "rejected":
      return [addQuote, free].filter(Boolean);
    case "quoting":
      return [addQuote].filter(Boolean);
    case "awaiting_approval":
      return can.approve
        ? [
            <Button key="approve" type="button" className={full} onClick={() => open({ kind: "approval", approve: true })}>
              Aprovar
            </Button>,
            <Button
              key="reject"
              type="button"
              variant="outline"
              className={full}
              onClick={() => open({ kind: "approval", approve: false })}
            >
              Não aprovar
            </Button>,
          ]
        : [];
    case "approved":
      return can.quoteUpdate
        ? [
            <Button key="buy" type="button" className={full} onClick={() => open({ kind: "buy", face: "approved", quote: null })}>
              Marcar compra
            </Button>,
          ]
        : [];
    default:
      return [];
  }
}

function StatusBlockView({
  request,
  settings,
  can,
  buttons,
  headingRef,
}: {
  request: PurchaseRequest;
  settings: ProcurementSettings | undefined;
  can: Permissions;
  buttons: React.ReactNode[];
  headingRef: React.RefObject<HTMLHeadingElement | null>;
}) {
  const block = statusBlock(request, {
    approvalRequired: requestNeedsApproval(settings, request),
    approvalFrom: approvalFromOf(settings),
    canSeePrices: can.seePrices,
    canUndoChoice: can.quoteUpdate,
  });
  const Icon = request.status === "rejected" ? XCircle : BLOCK_ICON[block.variant];
  return (
    <Alert variant={block.variant}>
      <Icon aria-hidden="true" />
      <AlertTitle>
        <h2 ref={headingRef} tabIndex={-1} className="text-base font-semibold focus-visible:outline-none">
          <span className="sr-only">Situação:</span> {block.title}
        </h2>
      </AlertTitle>
      <AlertDescription className="flex flex-col gap-3">
        <div className="flex flex-col gap-1 wrap-anywhere text-foreground">
          {block.lines.map((line) => (
            <p key={line}>{line}</p>
          ))}
        </div>
        {buttons.length > 0 ? <div className="flex flex-wrap gap-2">{buttons}</div> : null}
      </AlertDescription>
    </Alert>
  );
}

function RequestDetails({ request, canSeeProduct, canSeeTask }: { request: PurchaseRequest; canSeeProduct: boolean; canSeeTask: boolean }) {
  return (
    <section aria-labelledby="request-details" className="flex flex-col gap-3">
      <h2 id="request-details" className="text-lg font-semibold">
        O pedido
      </h2>
      <LabeledValueList>
        <LabeledValue label="Item" value={request.item} />
        {request.task ? (
          <LabeledValue
            label="Tarefa"
            value={
              canSeeTask ? (
                <TextLink href={taskHref(request.task.id)}>{taskText(request.task)}</TextLink>
              ) : (
                taskText(request.task)
              )
            }
          />
        ) : null}
        {request.product_id ? (
          <LabeledValue
            label="Produto do estoque"
            value={
              request.product_name === null ? (
                "Produto removido"
              ) : canSeeProduct ? (
                <TextLink href={productHref(request.product_id)}>{request.product_name}</TextLink>
              ) : (
                request.product_name
              )
            }
          />
        ) : null}
        <LabeledValue label="Quantidade" value={quantityText(request)} />
        <LabeledValue label="Solicitado por" value={request.requested_by} />
        <LabeledValue label="Data do pedido" value={formatCalendarDate(request.requested_on)} />
        <LabeledValue label="Observações" value={request.notes ? <LinkedText text={request.notes} /> : <EmptyValue hiddenText="não informado" />} />
      </LabeledValueList>
    </section>
  );
}

function rowButton(
  request: PurchaseRequest,
  quote: Quote,
  can: Permissions,
  settings: ProcurementSettings | undefined,
  open: (opened: Opened) => void,
  className?: string,
) {
  if (!can.quoteUpdate) return null;
  const choose = needsApproval(settings, quote.total);
  if (EDITABLE_QUOTES.includes(request.status) && choose !== undefined) {
    return (
      <Button
        type="button"
        size="sm"
        variant="outline"
        className={className}
        aria-label={choose ? `Escolher ${quote.store_name}` : `Marcar compra (${quote.store_name})`}
        onClick={() => open({ kind: "buy", face: choose ? "choose" : "buy", quote })}
      >
        {choose ? "Escolher loja" : "Marcar compra"}
      </Button>
    );
  }
  if (request.status === "approved" && request.approval?.quote_id === quote.id) {
    return (
      <Button
        type="button"
        size="sm"
        variant="outline"
        className={className}
        aria-label={`Marcar compra (${quote.store_name})`}
        onClick={() => open({ kind: "buy", face: "approved", quote: null })}
      >
        Marcar compra
      </Button>
    );
  }
  return null;
}

function quoteEntries(request: PurchaseRequest, quote: Quote, can: Permissions, open: (opened: Opened) => void, unmark: () => void): MenuEntry[] {
  const files = { kind: "action" as const, label: "Arquivos", onSelect: () => open({ kind: "files", quote }) };
  if (!EDITABLE_QUOTES.includes(request.status)) return [files];
  return [
    files,
    ...(can.quoteUpdate
      ? [
          request.mark?.quote_id === quote.id
            ? { kind: "action" as const, label: "Tirar a escolha", onSelect: unmark }
            : { kind: "action" as const, label: "Escolher esta", onSelect: () => open({ kind: "mark", quote }) },
          { kind: "action" as const, label: "Corrigir cotação", onSelect: () => open({ kind: "quote", quote }) },
        ]
      : []),
    ...(can.quoteDelete
      ? [{ kind: "destructive" as const, label: "Remover cotação", onSelect: () => open({ kind: "remove", quote }) }]
      : []),
  ];
}

function isMarked(request: PurchaseRequest, quote: Quote): boolean {
  return EDITABLE_QUOTES.includes(request.status) && request.mark?.quote_id === quote.id;
}

function QuoteMarks({ request, quote }: { request: PurchaseRequest; quote: Quote }) {
  const several = (request.quotes?.length ?? 0) >= 2;
  const chosen = request.choice?.quote_id === quote.id;
  return (
    <>
      {several && quote.lowest ? <LowestBadge /> : null}
      {chosen ? <ChoiceMark status={request.status} /> : null}
      {!chosen && isMarked(request, quote) ? <ChosenBadge /> : null}
    </>
  );
}

function moreText(request: PurchaseRequest, quote: Quote): string | null {
  if ((request.quotes?.length ?? 0) < 2 || quote.lowest || request.lowest_total === null) return null;
  return `${formatMoney(quote.total - request.lowest_total)} a mais`;
}

function QuotesSection({
  request,
  can,
  settings,
  open,
  unmark,
}: {
  request: PurchaseRequest;
  can: Permissions;
  settings: ProcurementSettings | undefined;
  open: (opened: Opened) => void;
  unmark: () => void;
}) {
  const isDesktop = useMediaQuery("(min-width: 768px)", true);
  const quotes = request.quotes ?? [];
  const locked = lockedLine(request.status);
  const per = perUnit(request.unit);
  const chosen = EDITABLE_QUOTES.includes(request.status) ? chosenText(request) : null;
  const heading = (
    <h2 id="quotes-heading" tabIndex={-1} className="text-lg font-semibold focus-visible:outline-none">
      Cotações
    </h2>
  );

  if (quotes.length === 0) {
    const open_ = request.status === "waiting" || request.status === "rejected";
    return (
      <section aria-labelledby="quotes-heading" className="flex flex-col gap-3">
        {heading}
        {open_ ? (
          <EmptyState
            icon={Store}
            headingLevel={3}
            title="Nenhuma cotação ainda"
            description={
              can.quoteCreate
                ? "Registre o que cada loja cobrou pelo produto e pela mão de obra, ou marque a compra direto se ela não precisa de cotação. Pode ser quantas lojas você consultar."
                : "O comprador ainda não registrou cotações."
            }
            action={
              can.quoteCreate ? (
                <Button type="button" variant="outline" onClick={() => open({ kind: "quote", quote: null })}>
                  Adicionar cotação
                </Button>
              ) : null
            }
          />
        ) : (
          <p className="text-sm text-muted-foreground">
            Este pedido não tem cotações: a loja e o valor foram digitados na compra.
          </p>
        )}
      </section>
    );
  }

  const menuLabel = (quote: Quote) => `Ações da cotação ${quote.store_name}`;

  return (
    <section aria-labelledby="quotes-heading" className="flex flex-col gap-3">
      {heading}
      {locked ? <p className="text-sm text-muted-foreground">{locked}</p> : null}
      {isDesktop ? (
        <Table>
          <TableCaption className="sr-only">{`Cotações do pedido ${request.number}`}</TableCaption>
          <TableHeader>
            <TableRow>
              <TableHead scope="col">Loja</TableHead>
              <TableHead scope="col" className="text-right">
                <span aria-hidden="true">
                  Produto <span className="block font-normal text-muted-foreground">{per}</span>
                </span>
                <span className="sr-only">{`Preço por unidade, ${per}`}</span>
              </TableHead>
              <TableHead scope="col" className="text-right">
                <span aria-hidden="true">
                  Mão de obra <span className="block font-normal text-muted-foreground">{per}</span>
                </span>
                <span className="sr-only">{`Preço da mão de obra, ${per}`}</span>
              </TableHead>
              <TableHead scope="col" className="text-right">
                Total
              </TableHead>
              <TableHead scope="col" className="text-right">
                <span className="sr-only">Ações</span>
              </TableHead>
            </TableRow>
          </TableHeader>
          <TableBody>
            {quotes.map((quote) => {
              const more = moreText(request, quote);
              return (
                <TableRow key={quote.id}>
                  <TableCell className="whitespace-normal">
                    <span id={`quote-${quote.id}`} tabIndex={-1} className="flex flex-wrap items-center gap-2 focus-visible:outline-none">
                      <span className="wrap-anywhere">{quote.store_name}</span>
                      <QuoteMarks request={request} quote={quote} />
                    </span>
                    <QuoteFacts request={request} quote={quote} />
                  </TableCell>
                  <TableCell className="text-right tabular-nums">
                    <Money value={quote.product_unit_price} />
                  </TableCell>
                  <TableCell className="text-right tabular-nums">
                    <Money value={quote.service_unit_price} />
                  </TableCell>
                  <TableCell className="text-right tabular-nums">
                    <span className="flex flex-col items-end">
                      <Money value={quote.total} className="font-semibold" />
                      {more ? <span className="text-sm text-muted-foreground">{more}</span> : null}
                    </span>
                  </TableCell>
                  <TableCell className="text-right">
                    <span className="flex items-center justify-end gap-2">
                      {rowButton(request, quote, can, settings, open)}
                      <ActionsMenu label={menuLabel(quote)} entries={quoteEntries(request, quote, can, open, unmark)} />
                    </span>
                  </TableCell>
                </TableRow>
              );
            })}
          </TableBody>
        </Table>
      ) : (
        <ul className="flex flex-col divide-y border-y">
          {quotes.map((quote) => {
            const more = moreText(request, quote);
            return (
              <li key={quote.id} className="flex flex-col gap-1 py-3">
                <div className="flex items-start justify-between gap-2">
                  <span id={`quote-${quote.id}`} tabIndex={-1} className="flex flex-wrap items-center gap-2 pt-2.5 focus-visible:outline-none">
                    <span className="font-medium wrap-anywhere">{quote.store_name}</span>
                    <QuoteMarks request={request} quote={quote} />
                  </span>
                  <ActionsMenu label={menuLabel(quote)} entries={quoteEntries(request, quote, can, open, unmark)} />
                </div>
                <span className="text-lg font-semibold tabular-nums">
                  {formatMoney(quote.total)}
                  {more ? <span className="text-sm font-normal text-muted-foreground">{` · ${more}`}</span> : null}
                </span>
                <span className="text-sm text-muted-foreground tabular-nums">
                  {`Produto ${formatMoney(quote.product_unit_price)} + mão de obra ${formatMoney(quote.service_unit_price)}, ${per}`}
                </span>
                <QuoteFacts request={request} quote={quote} />
                {rowButton(request, quote, can, settings, open, "mt-1 h-11 w-full")}
              </li>
            );
          })}
        </ul>
      )}
      {chosen ? <p className="text-sm wrap-anywhere">{chosen}</p> : null}
      {quotes.some(hasOwnTerms) ? null : (
        <p className="text-sm text-muted-foreground">
          {`Total de cada loja: ${quantityText(request)} × (produto + mão de obra).`}
        </p>
      )}
    </section>
  );
}

function moreEntries(request: PurchaseRequest, can: Permissions, open: (opened: Opened) => void): MenuEntry[] {
  const status = request.status;
  return [
    ...(can.quoteUpdate && (status === "awaiting_approval" || status === "approved")
      ? [{ kind: "action" as const, label: "Desfazer escolha", onSelect: () => open({ kind: "undo", step: "choice" }) }]
      : []),
    ...(can.quoteUpdate && status === "bought"
      ? [
          {
            kind: "action" as const,
            label: "Desfazer compra",
            onSelect: () => open({ kind: "undo", step: "buy" }),
            disabledReason: request.expense?.recorded ? "O pedido já tem despesa lançada. Desfaça a despesa antes." : null,
          },
        ]
      : []),
    ...(can.history ? [{ kind: "link" as const, label: "Ver histórico", href: historyHref(request.id) }] : []),
    ...(can.cancel && status !== "canceled"
      ? [
          {
            kind: "destructive" as const,
            label: "Cancelar pedido",
            onSelect: () => open({ kind: "cancel" }),
            disabledReason: status === "bought" ? "Já foi comprado. Desfaça a compra antes." : null,
          },
        ]
      : []),
  ];
}

function RequestView({
  request,
  launched,
  timedOut,
  renderCategory,
  receiptsActive,
  onLaunched,
  onArrived,
  onRefresh,
}: {
  request: PurchaseRequest;
  launched: boolean;
  timedOut: boolean;
  renderCategory: RenderCategory | undefined;
  receiptsActive: boolean;
  onLaunched: () => void;
  onArrived: () => void;
  onRefresh: () => void;
}) {
  const can = usePermissions();
  const settings = useProcurementSettings();
  const unmark = useUnmark(request.id);
  const isDesktop = useMediaQuery("(min-width: 768px)", true);
  const [opened, setOpened] = useState<Opened | null>(null);
  const [dialogOpen, setDialogOpen] = useState(false);
  const [announcement, setAnnouncement] = useState("");
  const [focusNext, setFocusNext] = useState<string | null>(null);
  const blockHeading = useRef<HTMLHeadingElement>(null);

  const arrived = launched && !request.pending_expense;
  const [cameFromLaunch, setCameFromLaunch] = useState(launched);
  if (launched && !cameFromLaunch) setCameFromLaunch(true);
  const recorded = request.status === "bought" && !request.pending_expense;
  const arrival = cameFromLaunch && recorded ? `${expenseState(request) ?? "Despesa lançada"}.` : "";
  useEffect(() => {
    if (arrived) onArrived();
  }, [arrived, onArrived]);

  const open = (next: Opened) => {
    setFocusNext(null);
    setOpened(next);
    setDialogOpen(true);
  };
  const changeOpen = (next: boolean) => setDialogOpen(next);
  const refreshAll = () => {
    onRefresh();
    void settings.refetch();
  };
  const afterAction = (focus: string = "block") => {
    setFocusNext(focus);
  };
  const takeOff = async () => {
    try {
      await unmark.mutateAsync(request.version);
      notify.success("Escolha retirada.");
    } catch (error) {
      notify.error(errorMessage(error));
      refreshAll();
    }
  };
  const afterQuote = (saved: PurchaseRequest | null, quoteId: string | null) => {
    setAnnouncement(lowestAnnouncement(saved?.quotes ?? []) ?? "");
    afterAction(quoteId ? `quote-${quoteId}` : "quotes-heading");
  };
  const onCloseAutoFocus = (event: Event) => {
    const target = focusNext;
    setFocusNext(null);
    if (!target) return;
    event.preventDefault();
    const element = target === "block" ? blockHeading.current : document.getElementById(target);
    (element ?? blockHeading.current)?.focus();
  };

  const rules = rulesFor(settings.data, request);
  const overApproval = request.expense?.recorded
    ? overApprovalText(request.expense.amount, skippedApprovalFrom(settings.data, request))
    : null;
  const buttons = blockButtons(request, can, rules, open, isDesktop ? "block" : "header");
  const canceled = request.status === "canceled";
  const title = `Pedido ${request.number}`;
  const menu = moreEntries(request, can, open);

  return (
    <div className="mx-auto flex w-full max-w-3xl flex-col gap-6">
      <DocumentTitle title={title} />
      <PageHeader
        title={title}
        badges={
          <>
            <RequestStatusBadge status={request.status} />
            {launched && request.pending_expense ? null : <ExpenseBadge request={request} />}
          </>
        }
        description={`${request.requested_by} pediu em ${formatCalendarDate(request.requested_on)}`}
        breadcrumb={<PageBreadcrumb trail={[{ label: "Pedidos de compra", href: REQUESTS_PATH }]} current={title} />}
        primaryAction={!isDesktop && buttons.length > 0 ? <div className="flex flex-col gap-2">{buttons}</div> : null}
        actions={
          <>
            {can.edit && !canceled ? (
              <Button asChild variant="outline">
                <Link href={editRequestHref(request.id)}>Editar</Link>
              </Button>
            ) : null}
            <ActionsMenu label={`Mais ações do pedido ${request.number}`} entries={menu} />
          </>
        }
      />
      <StatusBlockView
        request={request}
        settings={rules}
        can={can}
        buttons={isDesktop ? buttons : []}
        headingRef={blockHeading}
      />
      {settings.isError ? (
        <Alert variant="warning">
          <TriangleAlert aria-hidden="true" />
          <AlertDescription className="flex flex-col items-start gap-2">
            <p>Não foi possível saber se a companhia exige aprovação.</p>
            <Button type="button" variant="outline" size="sm" onClick={() => void settings.refetch()}>
              Tentar de novo
            </Button>
          </AlertDescription>
        </Alert>
      ) : null}
      <RequestExpense request={request} waiting={launched} timedOut={timedOut} onRefresh={onRefresh} />
      {overApproval ? <WarningNote>{overApproval}</WarningNote> : null}
      <RequestDetails request={request} canSeeProduct={can.product} canSeeTask={can.task} />
      {can.seePrices && request.quotes !== null ? (
        <QuotesSection request={request} can={can} settings={rules} open={open} unmark={() => void takeOff()} />
      ) : null}
      {can.history ? (
        <p>
          <TextLink href={historyHref(request.id)}>Ver o histórico deste pedido</TextLink>
        </p>
      ) : null}
      <p role="status" aria-live="polite" className="sr-only">
        {announcement || arrival}
      </p>
      <QuoteDialog
        request={request}
        quote={opened?.kind === "quote" ? opened.quote : null}
        marked={opened?.kind === "quote" && opened.quote !== null && request.mark?.quote_id === opened.quote.id}
        open={dialogOpen && opened?.kind === "quote"}
        onOpenChange={changeOpen}
        onSaved={afterQuote}
        onRefresh={refreshAll}
        onCloseAutoFocus={onCloseAutoFocus}
      />
      <MarkDialog
        request={request}
        quote={opened?.kind === "mark" ? opened.quote : null}
        open={dialogOpen && opened?.kind === "mark"}
        onOpenChange={changeOpen}
        onDone={() => afterAction("quotes-heading")}
        onRefresh={refreshAll}
        onCloseAutoFocus={onCloseAutoFocus}
      />
      <RemoveQuoteDialog
        request={request}
        quote={opened?.kind === "remove" ? opened.quote : null}
        open={dialogOpen && opened?.kind === "remove"}
        onOpenChange={changeOpen}
        onRemoved={(saved) => afterQuote(saved, null)}
        onRefresh={refreshAll}
        onCloseAutoFocus={onCloseAutoFocus}
      />
      <QuoteSheet
        request={request}
        quote={opened?.kind === "files" ? opened.quote : null}
        badges={opened?.kind === "files" ? <QuoteMarks request={request} quote={opened.quote} /> : null}
        actions={[]}
        open={dialogOpen && opened?.kind === "files"}
        onOpenChange={changeOpen}
        onCloseAutoFocus={onCloseAutoFocus}
      />
      <ChooseBuyDialog
        request={request}
        quote={opened?.kind === "buy" ? opened.quote : null}
        face={opened?.kind === "buy" ? opened.face : "buy"}
        approvalFrom={opened?.kind === "buy" ? opened.approvalFrom : null}
        open={dialogOpen && opened?.kind === "buy"}
        renderCategory={renderCategory}
        receiptsActive={receiptsActive}
        onOpenChange={changeOpen}
        onDone={(saved, bill) => {
          if ((bill === "created" || bill === "launched") && saved.pending_expense) onLaunched();
          afterAction();
        }}
        onRefresh={refreshAll}
        onCloseAutoFocus={onCloseAutoFocus}
      />
      <ApprovalDialog
        request={request}
        approve={opened?.kind === "approval" ? opened.approve : true}
        open={dialogOpen && opened?.kind === "approval"}
        onOpenChange={changeOpen}
        onDone={() => afterAction()}
        onRefresh={refreshAll}
        onCloseAutoFocus={onCloseAutoFocus}
      />
      <CancelRequestDialog
        request={request}
        open={dialogOpen && opened?.kind === "cancel"}
        onOpenChange={changeOpen}
        onDone={() => afterAction()}
        onRefresh={refreshAll}
        onCloseAutoFocus={onCloseAutoFocus}
      />
      <UndoDialog
        request={request}
        step={opened?.kind === "undo" ? opened.step : "choice"}
        open={dialogOpen && opened?.kind === "undo"}
        onOpenChange={changeOpen}
        onDone={() => afterAction()}
        onRefresh={() => {
          setDialogOpen(false);
          refreshAll();
        }}
        onCloseAutoFocus={onCloseAutoFocus}
      />
    </div>
  );
}

function RequestSkeleton() {
  return (
    <div className="flex flex-col gap-4" aria-busy="true">
      <Skeleton className="h-28" />
      <Skeleton className="h-40" />
      <Skeleton className="h-32" />
    </div>
  );
}

export function PurchaseRequestPage({
  id,
  renderCategory,
  receiptsActive = false,
}: {
  id: string;
  renderCategory?: RenderCategory;
  receiptsActive?: boolean;
}) {
  const canRead = useCan("purchase_request:read");
  const queryClient = useQueryClient();
  const [expense, setExpense] = useQueryState("despesa", parseAsString);
  const launched = expense === "lancada";
  const { restart, timedOut, ...request } = useRequestAwaitingExpense(id, launched);
  const requestError = usePageError(request);
  const onArrived = useCallback(() => {
    void setExpense(null);
    void queryClient.invalidateQueries({ queryKey: purchaseRequestKeys.lists() });
  }, [queryClient, setExpense]);
  if (!canRead || (isApiError(requestError) && requestError.status === 403)) return <ForbiddenState />;
  if (isApiError(requestError) && requestError.status === 404) {
    return <NotFoundState listName="pedidos de compra" listHref={REQUESTS_PATH} />;
  }
  if (!request.data) {
    return (
      <div className="mx-auto flex w-full max-w-3xl flex-col gap-6">
        <PageHeader
          title="Pedido de compra"
          breadcrumb={<PageBreadcrumb trail={[{ label: "Pedidos de compra", href: REQUESTS_PATH }]} current="Pedido" />}
        />
        {request.error ? (
          <ErrorAlert message={errorMessage(request.error)} onRetry={() => void request.refetch()} />
        ) : (
          <RequestSkeleton />
        )}
      </div>
    );
  }
  return (
    <RequestView
      request={request.data}
      launched={launched}
      timedOut={timedOut}
      renderCategory={renderCategory}
      receiptsActive={receiptsActive}
      onLaunched={() => void setExpense("lancada")}
      onArrived={onArrived}
      onRefresh={() => {
        restart();
        void request.refetch();
      }}
    />
  );
}

