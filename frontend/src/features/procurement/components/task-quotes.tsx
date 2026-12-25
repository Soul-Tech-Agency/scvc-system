"use client";

import Link from "next/link";
import { useEffect, useRef, useState } from "react";

import { ErrorAlert } from "@/components/shared/error-state";
import { ExternalLink } from "@/components/shared/external-link";
import { Money } from "@/components/shared/formatted-values";
import { TextLink } from "@/components/shared/text-link";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import { Table, TableBody, TableCaption, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { useCan } from "@/lib/account/active-company-context";
import { errorMessage, isApiError } from "@/lib/api/api-error";
import { formatMoney } from "@/lib/formatters";
import { notify } from "@/lib/notify";
import { useMediaQuery } from "@/lib/use-media-query";
import { cn } from "@/lib/utils";

import {
  useProcurementSettings,
  useTaskRequests,
  useUnmark,
  type PurchaseRequest,
  type Quote,
  type RegisterPurchaseRequestBody,
} from "../api/purchase-requests";
import { compareQuotes, hasSeveralModels, modelKey, modelsOf, type ComparedQuote } from "../lib/compare-quotes";
import { launchHref, launchKind, type ExpenseRights } from "../lib/expense";
import { chosenText, quantityText } from "../lib/labels";
import { requestHref } from "../lib/paths";
import { statusBlock } from "../lib/status-block";
import { ChooseBuyDialog, type BuyFace } from "./choose-buy-dialog";
import { MarkDialog } from "./mark-dialog";
import { QuoteDialog, RemoveQuoteDialog, type QuoteTask, type Unanswered } from "./quote-dialog";
import { QuoteSheet, type QuoteAction } from "./quote-sheet";
import { ChoiceMark, ChosenBadge, ExpenseBadge, LowestBadge, RequestStatusBadge } from "./request-badges";
import { ExpenseLine, useExpenseRights } from "./request-expense";

export type TaskPurchases = { nextStep: boolean; openRequests: readonly string[] };

const HEADING_ID = "task-quotes";
const INVITE = "Precisa comprar algo para esta tarefa? Registre o preço de cada loja e compare os totais aqui.";
const CLOSED = ["bought", "canceled"];
const EDITABLE = ["quoting", "rejected"];
const DECIDED = ["awaiting_approval", "approved", "rejected", "bought", "canceled"];

type Rights = { add: boolean; edit: boolean; remove: boolean; buy: boolean; openRequest: boolean; expense: ExpenseRights };

type Opened =
  | { kind: "add" }
  | { kind: "sheet" | "edit" | "remove" | "mark"; quote: Quote }
  | { kind: "buy"; face: BuyFace; quote: Quote | null };

type NextStep = { label: string; face: BuyFace; quote: Quote | null } | { label: string; href: string };

function markedQuote(request: PurchaseRequest): Quote | null {
  if (!EDITABLE.includes(request.status)) return null;
  return request.quotes?.find((quote) => quote.id === request.mark?.quote_id) ?? null;
}

function nextStepOf(request: PurchaseRequest, rights: Rights, approvalRequired: boolean | undefined): NextStep | null {
  const kind = launchKind(request, rights.expense);
  if (kind) return { label: "Lançar despesa", href: launchHref(kind, request.id) };
  if (!rights.buy) return null;
  if (request.status === "approved") return { label: "Marcar compra", face: "approved", quote: null };
  const quote = markedQuote(request);
  if (!quote || approvalRequired === undefined) return null;
  return approvalRequired
    ? { label: "Enviar para aprovação", face: "choose", quote }
    : { label: "Transformar em compra", face: "buy", quote };
}

function QuoteBadges({ request, compared }: { request: PurchaseRequest; compared: ComparedQuote }) {
  const { quote, mark } = compared;
  return (
    <>
      {mark ? <LowestBadge ofModel={mark === "lowest_of_model"} /> : null}
      {request.choice?.quote_id === quote.id ? <ChoiceMark status={request.status} /> : null}
      {markedQuote(request)?.id === quote.id ? <ChosenBadge /> : null}
    </>
  );
}

function ModelFilter({ quotes, value, onChange }: { quotes: readonly Quote[]; value: string | null; onChange: (model: string | null) => void }) {
  if (!hasSeveralModels(quotes)) return null;
  const options = [{ key: null, label: "Todos os modelos" }, ...modelsOf(quotes)];
  return (
    <div role="group" aria-label="Produto ou modelo" className="flex flex-wrap gap-2">
      {options.map((option) => (
        <Button
          key={option.key ?? ""}
          type="button"
          size="sm"
          variant={value === option.key ? "secondary" : "outline"}
          aria-pressed={value === option.key}
          onClick={() => onChange(option.key)}
          className="h-auto min-h-9 rounded-full whitespace-normal wrap-anywhere max-md:min-h-11"
        >
          {option.label}
        </Button>
      ))}
    </div>
  );
}

function QuoteRows({
  request,
  rows,
  canMark,
  open,
}: {
  request: PurchaseRequest;
  rows: readonly ComparedQuote[];
  canMark: boolean;
  open: (opened: Opened) => void;
}) {
  const isDesktop = useMediaQuery("(min-width: 768px)", true);
  const marked = markedQuote(request);
  const storeButton = (quote: Quote, className?: string) => (
    <Button
      type="button"
      variant="link"
      className={cn("h-auto justify-start p-0 text-left whitespace-normal wrap-anywhere", className)}
      onClick={() => open({ kind: "sheet", quote })}
    >
      {quote.store_name}
    </Button>
  );
  const more = (compared: ComparedQuote) => (compared.more > 0 ? `${formatMoney(compared.more)} a mais` : null);
  if (!isDesktop) {
    return (
      <ul className="flex flex-col divide-y border-y">
        {rows.map((compared) => (
          <li key={compared.quote.id} className="flex flex-col gap-1 py-2">
            <div className="flex flex-wrap items-center gap-x-2">
              {storeButton(compared.quote, "min-h-11")}
              <QuoteBadges request={request} compared={compared} />
            </div>
            <span className="font-semibold tabular-nums">
              {formatMoney(compared.quote.total)}
              {more(compared) ? <span className="text-sm font-normal text-muted-foreground">{` · ${more(compared)}`}</span> : null}
            </span>
            {compared.quote.model ? <span className="text-sm text-muted-foreground wrap-anywhere">{compared.quote.model}</span> : null}
          </li>
        ))}
      </ul>
    );
  }
  return (
    <Table>
      <TableCaption className="sr-only">{`Cotações do pedido ${request.number}`}</TableCaption>
      <TableHeader>
        <TableRow>
          <TableHead scope="col">Loja</TableHead>
          <TableHead scope="col" className="text-right">
            Preço por unidade
          </TableHead>
          <TableHead scope="col" className="text-right">
            Frete
          </TableHead>
          <TableHead scope="col" className="text-right">
            Total
          </TableHead>
          <TableHead scope="col">
            <span className="sr-only">Ações</span>
          </TableHead>
        </TableRow>
      </TableHeader>
      <TableBody>
        {rows.map((compared) => {
          const { quote } = compared;
          return (
            <TableRow key={quote.id}>
              <TableCell className="whitespace-normal">
                <span className="flex flex-col items-start gap-0.5">
                  <span className="flex flex-wrap items-center gap-2">
                    {storeButton(quote)}
                    <QuoteBadges request={request} compared={compared} />
                  </span>
                  {quote.model ? <span className="text-sm text-muted-foreground wrap-anywhere">{quote.model}</span> : null}
                  {quote.link ? <ExternalLink address={quote.link} label={`Link da ${quote.store_name}:`} className="text-sm" /> : null}
                </span>
              </TableCell>
              <TableCell className="text-right tabular-nums">
                <span className="flex flex-col items-end">
                  <Money value={quote.product_unit_price} />
                  {quote.service_unit_price > 0 ? (
                    <span className="text-sm text-muted-foreground">{`+ mão de obra ${formatMoney(quote.service_unit_price)}`}</span>
                  ) : null}
                </span>
              </TableCell>
              <TableCell className="text-right tabular-nums">
                <Money value={quote.freight} />
              </TableCell>
              <TableCell className="text-right tabular-nums">
                <span className="flex flex-col items-end">
                  <Money value={quote.total} className="font-semibold" />
                  {more(compared) ? <span className="text-sm text-muted-foreground">{more(compared)}</span> : null}
                </span>
              </TableCell>
              <TableCell className="text-right">
                {canMark && marked?.id !== quote.id ? (
                  <Button
                    type="button"
                    size="sm"
                    variant="outline"
                    aria-label={`Escolher a ${quote.store_name}`}
                    onClick={() => open({ kind: "mark", quote })}
                  >
                    Escolher
                  </Button>
                ) : null}
              </TableCell>
            </TableRow>
          );
        })}
      </TableBody>
    </Table>
  );
}

function ItemCard({
  request,
  task,
  rights,
  approvalRequired,
  isPrimary,
  onRefresh,
}: {
  request: PurchaseRequest;
  task: QuoteTask;
  rights: Rights;
  approvalRequired: boolean | undefined;
  isPrimary: boolean;
  onRefresh: () => void;
}) {
  const unmark = useUnmark(request.id);
  const [model, setModel] = useState<string | null>(null);
  const [opened, setOpened] = useState<Opened | null>(null);
  const [isOpen, setIsOpen] = useState(false);
  const [focusHeading, setFocusHeading] = useState(false);
  const headingId = `task-item-${request.id}`;
  const quotes = request.quotes ?? [];
  const filter = quotes.some((quote) => modelKey(quote) === model) ? model : null;
  const rows = compareQuotes(quotes, filter);
  const editable = EDITABLE.includes(request.status);
  const marked = markedQuote(request);
  const chosen = marked ? chosenText(request) : null;
  const step = nextStepOf(request, rights, approvalRequired);
  const decided = DECIDED.includes(request.status)
    ? statusBlock(request, { approvalRequired, canSeePrices: true, canUndoChoice: false }).title
    : null;

  const open = (next: Opened) => {
    setFocusHeading(false);
    setOpened(next);
    setIsOpen(true);
  };
  const done = () => setFocusHeading(true);
  const shown = (kind: Opened["kind"]) => isOpen && opened?.kind === kind;
  const quoteOf = (kind: "sheet" | "edit" | "remove" | "mark") => (opened?.kind === kind ? opened.quote : null);
  const common = {
    request,
    onOpenChange: setIsOpen,
    onRefresh,
    onCloseAutoFocus: (event: Event) => {
      if (!focusHeading) return;
      setFocusHeading(false);
      event.preventDefault();
      document.getElementById(headingId)?.focus();
    },
  };

  const takeOff = async () => {
    setIsOpen(false);
    try {
      await unmark.mutateAsync(request.version);
      notify.success("Escolha retirada.");
    } catch (error) {
      notify.error(errorMessage(error));
      onRefresh();
    }
  };

  const sheetQuote = quoteOf("sheet");
  const sheetRow = rows.find((row) => row.quote.id === sheetQuote?.id);
  const actions: QuoteAction[] = [];
  if (sheetQuote && editable && rights.edit) {
    actions.push(
      marked?.id === sheetQuote.id
        ? { label: "Tirar a escolha", onSelect: () => void takeOff() }
        : { label: "Escolher esta", variant: "default", onSelect: () => open({ kind: "mark", quote: sheetQuote }) },
      { label: "Corrigir cotação", onSelect: () => open({ kind: "edit", quote: sheetQuote }) },
    );
  }
  if (sheetQuote && editable && rights.remove) {
    actions.push({ label: "Remover cotação", variant: "destructive", onSelect: () => open({ kind: "remove", quote: sheetQuote }) });
  }

  return (
    <li aria-labelledby={headingId} className="flex min-w-0 flex-col gap-3 rounded-lg border p-4">
      <div className="flex flex-col gap-1">
        <div className="flex flex-wrap items-center gap-2">
          <h3 id={headingId} tabIndex={-1} className="font-semibold wrap-anywhere focus-visible:outline-none">
            {request.item}
          </h3>
          <RequestStatusBadge status={request.status} />
          <ExpenseBadge request={request} />
        </div>
        <p className="text-sm text-muted-foreground">
          {`${quantityText(request)} · `}
          {rights.openRequest ? (
            <TextLink href={requestHref(request.id)}>{`Pedido ${request.number}`}</TextLink>
          ) : (
            `Pedido ${request.number}`
          )}
        </p>
      </div>
      <ModelFilter quotes={quotes} value={filter} onChange={setModel} />
      {rows.length > 0 ? <QuoteRows request={request} rows={rows} canMark={editable && rights.edit} open={open} /> : null}
      {chosen ? <p className="text-sm wrap-anywhere">{chosen}</p> : null}
      {decided ? <p className="text-sm font-medium wrap-anywhere">{decided}</p> : null}
      {request.expense ? <ExpenseLine request={request} /> : null}
      <div className="flex flex-wrap gap-2 empty:hidden max-md:flex-col">
        {step && "href" in step ? (
          <Button asChild variant={isPrimary ? "default" : "outline"} className="max-md:h-11">
            <Link href={step.href}>{step.label}</Link>
          </Button>
        ) : step ? (
          <Button
            type="button"
            variant={isPrimary ? "default" : "outline"}
            className="max-md:h-11"
            onClick={() => open({ kind: "buy", face: step.face, quote: step.quote })}
          >
            {step.label}
          </Button>
        ) : null}
        {rights.add && (editable || request.status === "waiting") ? (
          <Button type="button" variant="outline" className="max-md:h-11" onClick={() => open({ kind: "add" })}>
            Adicionar cotação
          </Button>
        ) : null}
      </div>
      <QuoteSheet
        {...common}
        quote={sheetQuote}
        badges={sheetRow ? <QuoteBadges request={request} compared={sheetRow} /> : null}
        actions={actions}
        open={shown("sheet")}
      />
      <QuoteDialog
        {...common}
        task={task}
        quote={quoteOf("edit")}
        marked={marked !== null && marked.id === quoteOf("edit")?.id}
        open={shown("add") || shown("edit")}
        onSaved={done}
      />
      <RemoveQuoteDialog {...common} quote={quoteOf("remove")} open={shown("remove")} onRemoved={done} />
      <MarkDialog {...common} quote={quoteOf("mark")} open={shown("mark")} onDone={done} />
      <ChooseBuyDialog
        {...common}
        quote={opened?.kind === "buy" ? opened.quote : null}
        face={opened?.kind === "buy" ? opened.face : "buy"}
        open={shown("buy")}
        onDone={done}
      />
    </li>
  );
}

function isSameItem(request: PurchaseRequest, body: RegisterPurchaseRequestBody): boolean {
  return (
    request.item === body.item &&
    Boolean(
      request.quotes?.some(
        (quote) => quote.store_name === body.quote?.store_name && quote.product_unit_price === body.quote.product_unit_price,
      ),
    )
  );
}

export function TaskQuotes({
  task,
  isOpen,
  responsible,
  onChange,
}: {
  task: QuoteTask;
  isOpen: boolean;
  responsible: boolean;
  onChange?: (purchases: TaskPurchases) => void;
}) {
  const canReadRequests = useCan("purchase_request:read");
  const canReadQuotes = useCan("quote:read");
  const canCreateRequest = useCan("purchase_request:create");
  const canCreateQuote = useCan("quote:create");
  const canUpdateQuote = useCan("quote:update");
  const canRemoveQuote = useCan("quote:delete");
  const expense = useExpenseRights();
  const canSee = responsible || (canReadRequests && canReadQuotes);
  const canStart = responsible || (canCreateRequest && canCreateQuote);
  const list = useTaskRequests(task.id, canSee);
  const settings = useProcurementSettings({ enabled: canSee && canUpdateQuote });
  const [adding, setAdding] = useState(false);
  const saved = useRef(false);

  const rights: Rights = {
    add: responsible || canCreateQuote,
    edit: responsible || canUpdateQuote,
    remove: canRemoveQuote,
    buy: canUpdateQuote,
    openRequest: canReadRequests,
    expense: { title: expense.title && canReadRequests, input_purchase: expense.input_purchase && canReadRequests },
  };
  const approvalRequired = settings.data?.approval_required;
  const requests = list.requests ?? [];
  const firstStep = requests.find((request) => nextStepOf(request, rights, approvalRequired) !== null)?.id;
  const nextStep = firstStep !== undefined;
  const openNumbers = requests
    .filter((request) => !CLOSED.includes(request.status))
    .map((request) => request.number)
    .join(",");

  useEffect(() => {
    onChange?.({ nextStep, openRequests: openNumbers === "" ? [] : openNumbers.split(",") });
  }, [onChange, nextStep, openNumbers]);

  if (!canSee || (isApiError(list.error) && list.error.status === 403)) return null;

  const isEmpty = list.data !== undefined && requests.length === 0;
  if (isEmpty && !(canStart && isOpen)) return null;

  const refresh = () => {
    void list.refetch();
    if (canUpdateQuote) void settings.refetch();
  };

  const findUnanswered = async (body: RegisterPurchaseRequestBody): Promise<Unanswered> => {
    const known = new Set(requests.map((request) => request.id));
    const fresh = await list.refetch();
    if (fresh.isError || !fresh.data) return "unknown";
    const found = fresh.data.data.some((row) => !known.has(row.id) && isSameItem({ ...row, quotes: row.quotes ?? null }, body));
    return found ? "saved" : "not_saved";
  };

  const addButton = (label: string) => (
    <Button type="button" variant="outline" className="self-start max-md:h-11 max-md:w-full" onClick={() => setAdding(true)}>
      {label}
    </Button>
  );

  return (
    <section aria-labelledby={HEADING_ID} className={cn("flex min-w-0 flex-col gap-3", isEmpty && "md:order-last")}>
      <h2 id={HEADING_ID} tabIndex={-1} className="text-lg font-semibold focus-visible:outline-none">
        Cotações
      </h2>
      {isEmpty ? (
        <div className="flex flex-col gap-3 rounded-lg border p-4">
          <p className="text-muted-foreground">{INVITE}</p>
          {addButton("Adicionar cotação")}
        </div>
      ) : list.data ? (
        <>
          {settings.isError ? (
            <ErrorAlert message="Não foi possível saber se a companhia exige aprovação." onRetry={() => void settings.refetch()} />
          ) : null}
          <ul className="flex flex-col gap-4">
            {requests.map((request) => (
              <ItemCard
                key={request.id}
                request={request}
                task={task}
                rights={rights}
                approvalRequired={approvalRequired}
                isPrimary={request.id === firstStep}
                onRefresh={refresh}
              />
            ))}
          </ul>
          {canStart ? addButton("Cotar outro item") : null}
        </>
      ) : list.isError ? (
        <ErrorAlert message={errorMessage(list.error)} onRetry={() => void list.refetch()} />
      ) : (
        <div role="status" aria-busy="true" className="flex flex-col gap-3">
          <span className="sr-only">Carregando…</span>
          <Skeleton className="h-24" />
        </div>
      )}
      <QuoteDialog
        request={null}
        task={task}
        open={adding}
        onOpenChange={setAdding}
        onSaved={() => {
          saved.current = true;
        }}
        onUnanswered={findUnanswered}
        onRefresh={refresh}
        onCloseAutoFocus={(event) => {
          if (!saved.current) return;
          saved.current = false;
          event.preventDefault();
          document.getElementById(HEADING_ID)?.focus();
        }}
      />
    </section>
  );
}
