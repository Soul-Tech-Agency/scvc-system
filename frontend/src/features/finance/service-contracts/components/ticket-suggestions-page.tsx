"use client";

import { useInfiniteQuery, useQueryClient } from "@tanstack/react-query";
import { CircleAlert, Info, SearchX, XCircle } from "lucide-react";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { useEffect, useRef, useState, type MouseEvent } from "react";
import { useForm } from "react-hook-form";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { Form } from "@/components/shared/form";
import { FormActions } from "@/components/shared/form-actions";
import { DocumentTitle } from "@/components/shared/document-title";
import { EmptyState } from "@/components/shared/empty-state";
import { ErrorAlert } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { DateTime } from "@/components/shared/formatted-values";
import { GrainMerchantOnly } from "@/components/shared/grain-merchant-only";
import { NotFoundState } from "@/components/shared/not-found-state";
import { PageBreadcrumb } from "@/components/shared/page-breadcrumb";
import { PageHeader } from "@/components/shared/page-header";
import { PendingButton } from "@/components/shared/pending-button";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Skeleton } from "@/components/ui/skeleton";
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { useCan, useCanAny } from "@/lib/account/active-company-context";
import { NETWORK_ERROR_MESSAGE, errorMessage, isApiError, isNetworkError } from "@/lib/api/api-error";
import { formatCalendarDate, formatCount } from "@/lib/formatters";
import { LONG_TOAST_DURATION, notify } from "@/lib/notify";
import { formatQuantity } from "@/lib/units";

import { BlocksSkeleton, TitleSkeleton } from "../../components/detail-parts";
import { isForbidden, isNotFound } from "../../lib/page-errors";
import { usePoliteText } from "../../lib/use-polite-text";
import { serviceContractKeys } from "../api/keys";
import { fetchSuggestions, useLinkTickets, useServiceContract } from "../api/service-contracts";
import type { ServiceContract, TicketSummary } from "../api/types";
import {
  SCALE_CODES_PATH,
  SERVICE_CONTRACTS_PATH,
  clientOf,
  fullName,
  hasDrying,
  hasPointLine,
  isNotBillable,
  moistureOf,
  MOISTURE_TEXTS,
  serviceContractPath,
  ticketBasisGrams,
} from "../lib/names";
import { NotBillableBadge } from "./service-badges";
import { KilosOverSacks, MoistureCell, TicketCode } from "./ticket-parts";

export const MAX_SELECTION = 500;

export const SUGGESTION_TEXTS = {
  crumb: "Sugerir tickets",
  noLink: "Nada é vinculado até você confirmar. Vincular não muda o ticket, o estoque nem o saldo do cliente.",
  selectAll: "Selecionar os tickets carregados",
  loadMore: "Carregar mais tickets",
  loading: "Carregando…",
  allLoaded: "Todos os tickets foram carregados.",
  searching: "Procurando mais tickets…",
  max: "Máximo de 500 tickets por vez. Vincule estes e volte para os outros.",
  clear: "Limpar seleção",
  cancel: "Cancelar",
  linking: "Vinculando…",
  emptyTitle: "Nenhum ticket para sugerir",
  back: "Voltar ao contrato",
  scaleCodes: "Ver códigos da balança",
  closed: "Este contrato de serviço está encerrado e não recebe mais tickets.",
  conflict: "Algum ticket da seleção foi vinculado por outra pessoa. Nada foi vinculado. Atualize a lista e tente de novo.",
  refreshList: "Atualizar a lista",
  discardTitle: "Descartar a seleção?",
  discard: "Descartar",
  keepChoosing: "Continuar escolhendo",
};

export function suggestionsIntro(contract: ServiceContract): string {
  return `Entradas de ${contract.product_name ?? "produto"} de ${clientOf(contract)}, já lançadas no estoque, pesadas de ${formatCalendarDate(contract.delivery_from)} a ${formatCalendarDate(contract.delivery_until)} e que ainda não estão em nenhum contrato de serviço.`;
}

function emptyText(contract: ServiceContract): string {
  return `Não há entrada de ${contract.product_name ?? "produto"} de ${clientOf(contract)} lançada no estoque, pesada de ${formatCalendarDate(contract.delivery_from)} a ${formatCalendarDate(contract.delivery_until)}, fora de outro contrato de serviço. Confira se o ticket está lançado no estoque e se o código do produtor e do produto estão vinculados na balança.`;
}

export function linkButtonText(count: number): string {
  return count === 1 ? "Vincular 1 ticket" : `Vincular ${formatCount(count)} tickets`;
}

export function linkedText(count: number): string {
  return count === 1 ? "1 ticket vinculado." : `${formatCount(count)} tickets vinculados.`;
}

export function leveledChargesText(canceled: number, reduced: number): string | null {
  const parts = [
    canceled > 0 ? `${formatCount(canceled)} ${canceled === 1 ? "cancelada" : "canceladas"}` : null,
    reduced > 0 ? `${formatCount(reduced)} ${reduced === 1 ? "reduzida" : "reduzidas"}` : null,
  ].filter((part): part is string => part !== null);
  return parts.length === 0 ? null : `Taxas de retirada a cobrar: ${parts.join(", ")}. O saldo voltou.`;
}

type Refusal =
  | { kind: "ticket"; ticketId: string | null; message: string }
  | { kind: "closed"; message: string }
  | { kind: "conflict" }
  | { kind: "plain"; message: string };

function useSuggestions(contractId: string, enabled: boolean) {
  return useInfiniteQuery({
    queryKey: serviceContractKeys.suggestions(contractId),
    queryFn: ({ pageParam, signal }) => fetchSuggestions(contractId, pageParam, signal),
    initialPageParam: null as string | null,
    getNextPageParam: (last) => last.next_cursor,
    enabled,
    staleTime: 0,
  });
}

function SuggestionsView({ contract }: { contract: ServiceContract }) {
  const router = useRouter();
  const queryClient = useQueryClient();
  const canTickets = useCan("ticket:read");
  const canScaleCodes = useCanAny(["participant_alias:read", "product_alias:read"]);
  const suggestions = useSuggestions(contract.id, contract.status === "open");
  const link = useLinkTickets(contract.id);
  const barForm = useForm<Record<string, never>>();
  const [selected, setSelected] = useState<ReadonlySet<string>>(() => new Set());
  const [anchor, setAnchor] = useState<string | null>(null);
  const [refusal, setRefusal] = useState<Refusal | null>(null);
  const [discarding, setDiscarding] = useState(false);
  const firstNew = useRef<string | null>(null);
  const rows: TicketSummary[] = (suggestions.data?.pages ?? []).flatMap((page) => page.data);
  const nextCursor = suggestions.data?.pages.at(-1)?.next_cursor ?? null;
  const autoReading = rows.length === 0 && nextCursor !== null;
  const drying = hasDrying(contract);
  const perPoint = hasPointLine(contract);
  const basis = contract.billing_basis;
  const chosen: ReadonlySet<string> = suggestions.isFetching
    ? selected
    : new Set([...selected].filter((id) => rows.some((row) => row.id === id)));
  const full = chosen.size >= MAX_SELECTION;
  const selectedRows = rows.filter((row) => chosen.has(row.id));
  const grams = selectedRows.reduce((sum, row) => sum + ticketBasisGrams(row, basis), 0);
  const counter = `${formatCount(chosen.size)} selecionados · ${formatQuantity(grams, "kg")} · ${formatQuantity(grams, "sc")}`;
  const politeCounter = usePoliteText(full ? `${counter}. ${SUGGESTION_TEXTS.max}` : counter);

  useEffect(() => {
    if (autoReading && !suggestions.isFetchingNextPage && !suggestions.isError) void suggestions.fetchNextPage();
  }, [autoReading, suggestions]);

  useEffect(() => {
    const error = suggestions.error;
    if (isApiError(error) && error.status === 422 && error.field === "after") {
      void queryClient.resetQueries({ queryKey: serviceContractKeys.suggestions(contract.id) });
    }
  }, [suggestions.error, queryClient, contract.id]);

  useEffect(() => {
    const id = firstNew.current;
    if (!id) return;
    const box = document.getElementById(`selecionar-${id}`);
    if (box) {
      firstNew.current = null;
      box.focus();
    }
  });

  const toggle = (row: TicketSummary, event?: MouseEvent) => {
    setRefusal((current) => (current?.kind === "ticket" && current.ticketId === row.id ? null : current));
    setSelected((current) => {
      const next = new Set(current);
      if (event?.shiftKey && anchor) {
        const from = rows.findIndex((each) => each.id === anchor);
        const to = rows.findIndex((each) => each.id === row.id);
        if (from >= 0 && to >= 0) {
          const [start, end] = from < to ? [from, to] : [to, from];
          for (const each of rows.slice(start, end + 1)) {
            if (next.size >= MAX_SELECTION) break;
            next.add(each.id);
          }
          return next;
        }
      }
      if (next.has(row.id)) next.delete(row.id);
      else if (next.size < MAX_SELECTION) next.add(row.id);
      return next;
    });
    setAnchor(row.id);
  };

  const allLoaded = rows.length > 0 && rows.every((row) => chosen.has(row.id));
  const someLoaded = rows.some((row) => chosen.has(row.id));
  const toggleAll = () => {
    if (allLoaded || (someLoaded && full)) {
      setSelected(new Set());
      return;
    }
    const next = new Set(chosen);
    for (const row of rows) {
      if (next.size >= MAX_SELECTION) break;
      next.add(row.id);
    }
    setSelected(next);
  };

  const codeOf = (ticketId: string | null) =>
    rows.find((row) => row.id === ticketId)?.scale_code ?? null;

  const refreshList = async () => {
    setRefusal(null);
    await queryClient.resetQueries({ queryKey: serviceContractKeys.suggestions(contract.id) });
  };

  const submit = async () => {
    if (chosen.size === 0) return;
    setRefusal(null);
    const ids = selectedRows.map((row) => row.id);
    try {
      const linked = await link.mutateAsync(ids);
      const leveled = leveledChargesText(linked.canceled_shortfall_charge_ids.length, linked.reduced_shortfall_charges.length);
      const text = linkedText(linked.data.length || ids.length);
      notify.success(leveled ? `${text} ${leveled}` : text, leveled ? { duration: LONG_TOAST_DURATION } : {});
      router.push(`${serviceContractPath(contract.id)}#tickets`);
    } catch (error) {
      if (isNetworkError(error)) {
        setRefusal({ kind: "plain", message: NETWORK_ERROR_MESSAGE });
        return;
      }
      if (!isApiError(error)) throw error;
      if (error.status === 403) {
        notify.error(error.message);
        return;
      }
      if (error.code === "conflict") {
        setRefusal({ kind: "conflict" });
        return;
      }
      if (error.code === "service_contract_closed") {
        setSelected(new Set());
        setRefusal({ kind: "closed", message: error.message });
        return;
      }
      if (error.code === "ticket_not_linkable" || error.code === "ticket_already_linked") {
        const ticketId = typeof error.details.ticket_id === "string" ? error.details.ticket_id : null;
        setRefusal({ kind: "ticket", ticketId, message: error.message });
        window.setTimeout(() => {
          const box = ticketId ? document.getElementById(`selecionar-${ticketId}`) : null;
          if (box) {
            box.scrollIntoView({ block: "center" });
            box.focus();
          } else {
            document.getElementById("recusa")?.focus();
          }
        }, 0);
        return;
      }
      setRefusal({ kind: "plain", message: error.message });
    }
  };

  const cancel = () => {
    if (chosen.size > 0) setDiscarding(true);
    else router.push(serviceContractPath(contract.id));
  };

  const refusedId = refusal?.kind === "ticket" ? refusal.ticketId : null;
  const refusedCode = refusal?.kind === "ticket" ? (codeOf(refusal.ticketId) ?? null) : null;

  const alert = (() => {
    if (!refusal) return null;
    if (refusal.kind === "ticket") {
      const name = refusedCode ? `O ticket ${refusedCode}` : "Um ticket da seleção";
      return (
        <Alert id="recusa" variant="destructive" role="alert" tabIndex={-1}>
          <CircleAlert aria-hidden="true" />
          <AlertDescription className="flex flex-col items-start gap-3">
            <p>{`Nenhum ticket foi vinculado. ${name}: ${refusal.message}`}</p>
            <div className="flex flex-wrap gap-2">
              {refusal.ticketId && refusedCode && chosen.has(refusal.ticketId) ? (
                <Button
                  type="button"
                  variant="outline"
                  className="text-foreground"
                  onClick={() => {
                    const id = refusal.ticketId;
                    setSelected((current) => new Set([...current].filter((each) => each !== id)));
                    setRefusal(null);
                  }}
                >
                  {`Tirar o ticket ${refusedCode} da seleção`}
                </Button>
              ) : null}
              <Button type="button" variant="outline" className="text-foreground" onClick={() => void refreshList()}>
                {SUGGESTION_TEXTS.refreshList}
              </Button>
            </div>
          </AlertDescription>
        </Alert>
      );
    }
    if (refusal.kind === "closed") {
      return (
        <Alert variant="destructive" role="alert">
          <CircleAlert aria-hidden="true" />
          <AlertDescription className="flex flex-col items-start gap-3">
            <p>{refusal.message}</p>
            <Button asChild variant="outline" className="text-foreground">
              <Link href={serviceContractPath(contract.id)}>{SUGGESTION_TEXTS.back}</Link>
            </Button>
          </AlertDescription>
        </Alert>
      );
    }
    if (refusal.kind === "conflict") {
      return (
        <Alert variant="destructive" role="alert">
          <CircleAlert aria-hidden="true" />
          <AlertDescription className="flex flex-col items-start gap-3">
            <p>{SUGGESTION_TEXTS.conflict}</p>
            <Button type="button" variant="outline" className="text-foreground" onClick={() => void refreshList()}>
              {SUGGESTION_TEXTS.refreshList}
            </Button>
          </AlertDescription>
        </Alert>
      );
    }
    return (
      <Alert variant="destructive" role="alert">
        <CircleAlert aria-hidden="true" />
        <AlertDescription>{refusal.message}</AlertDescription>
      </Alert>
    );
  })();

  const title = `Sugerir tickets · ${fullName(contract)}`;
  const header = (
    <>
      <DocumentTitle title={title} />
      <PageHeader
        title={title}
        breadcrumb={
          <PageBreadcrumb
            trail={[
              { label: "Contratos de serviço", href: SERVICE_CONTRACTS_PATH },
              { label: contract.number, href: serviceContractPath(contract.id) },
            ]}
            current={SUGGESTION_TEXTS.crumb}
          />
        }
        description={
          <span className="flex flex-col gap-1">
            <span>{suggestionsIntro(contract)}</span>
            <span>{SUGGESTION_TEXTS.noLink}</span>
          </span>
        }
      />
    </>
  );

  if (contract.status === "closed") {
    return (
      <div className="mx-auto flex w-full max-w-6xl flex-col gap-6">
        {header}
        <Alert variant="info" role="status">
          <Info aria-hidden="true" />
          <AlertDescription className="flex flex-col items-start gap-3">
            <p>{SUGGESTION_TEXTS.closed}</p>
            <Button asChild variant="outline">
              <Link href={serviceContractPath(contract.id)}>{SUGGESTION_TEXTS.back}</Link>
            </Button>
          </AlertDescription>
        </Alert>
      </div>
    );
  }

  const loadingFirst = suggestions.isPending || autoReading;
  const nothing = !loadingFirst && !suggestions.isError && rows.length === 0;

  const loadMore = async () => {
    const before = rows.length;
    const result = await suggestions.fetchNextPage();
    const after = (result.data?.pages ?? []).flatMap((page) => page.data);
    firstNew.current = after[before]?.id ?? null;
  };

  return (
    <div className="mx-auto flex w-full max-w-6xl flex-col gap-6 pb-4">
      {header}
      {alert}
      {suggestions.isError && !(isApiError(suggestions.error) && suggestions.error.field === "after") ? (
        <ErrorAlert message={errorMessage(suggestions.error)} onRetry={() => void suggestions.refetch()} />
      ) : null}
      <p aria-live="polite" className="sr-only">
        {autoReading ? SUGGESTION_TEXTS.searching : ""}
      </p>
      {nothing ? (
        <EmptyState
          icon={SearchX}
          title={SUGGESTION_TEXTS.emptyTitle}
          description={emptyText(contract)}
          action={
            <div className="flex flex-wrap justify-center gap-2">
              <Button asChild variant="outline">
                <Link href={serviceContractPath(contract.id)}>{SUGGESTION_TEXTS.back}</Link>
              </Button>
              {canScaleCodes ? (
                <Button asChild variant="link">
                  <Link href={SCALE_CODES_PATH}>{SUGGESTION_TEXTS.scaleCodes}</Link>
                </Button>
              ) : null}
            </div>
          }
        />
      ) : (
        <div aria-busy={loadingFirst || suggestions.isFetchingNextPage} className="flex flex-col gap-3">
          <div className="rounded-lg border max-md:hidden">
            <Table>
              <caption className="sr-only">{`Tickets sugeridos para o contrato de serviço ${contract.number}`}</caption>
              <TableHeader>
                <TableRow className="hover:bg-transparent">
                  <TableHead className="w-12">
                    <Checkbox
                      aria-label={SUGGESTION_TEXTS.selectAll}
                      checked={allLoaded ? true : someLoaded ? "indeterminate" : false}
                      disabled={rows.length === 0}
                      onCheckedChange={toggleAll}
                    />
                  </TableHead>
                  <TableHead>Ticket</TableHead>
                  <TableHead>Pesagem</TableHead>
                  <TableHead className="text-right">{basis === "net_before_discounts" ? "Peso líquido (cobrado)" : "Peso líquido"}</TableHead>
                  <TableHead className="text-right">{basis === "final_after_discounts" ? "Peso final (cobrado)" : "Peso final"}</TableHead>
                  {drying ? <TableHead>Umidade</TableHead> : null}
                </TableRow>
              </TableHeader>
              <TableBody>
                {loadingFirst
                  ? Array.from({ length: 8 }, (_, index) => (
                      <TableRow key={index}>
                        <TableCell colSpan={drying ? 6 : 5}>
                          <Skeleton className="h-6 w-full" />
                        </TableCell>
                      </TableRow>
                    ))
                  : rows.map((row) => (
                      <SuggestionRow
                        key={row.id}
                        row={row}
                        checked={selected.has(row.id)}
                        disabled={full && !selected.has(row.id)}
                        refusal={refusedId === row.id && refusal?.kind === "ticket" ? refusal.message : null}
                        drying={drying}
                        perPoint={perPoint}
                        canTickets={canTickets}
                        onToggle={toggle}
                      />
                    ))}
              </TableBody>
            </Table>
          </div>
          <ul className="divide-y rounded-lg border md:hidden">
            {loadingFirst
              ? Array.from({ length: 5 }, (_, index) => (
                  <li key={index} className="p-3">
                    <Skeleton className="h-10 w-full" />
                  </li>
                ))
              : rows.map((row) => (
                  <SuggestionItem
                    key={row.id}
                    row={row}
                    checked={selected.has(row.id)}
                    disabled={full && !selected.has(row.id)}
                    refusal={refusedId === row.id && refusal?.kind === "ticket" ? refusal.message : null}
                    drying={drying}
                    perPoint={perPoint}
                    canTickets={canTickets}
                    onToggle={toggle}
                  />
                ))}
          </ul>
          {!loadingFirst ? (
            <div className="flex flex-col items-start gap-2 md:flex-row md:items-center md:justify-between">
              <p className="text-sm text-muted-foreground">
                {nextCursor === null ? SUGGESTION_TEXTS.allLoaded : rows.length === 1 ? "1 ticket carregado" : `${formatCount(rows.length)} tickets carregados`}
              </p>
              {nextCursor !== null ? (
                <PendingButton
                  type="button"
                  variant="outline"
                  pending={suggestions.isFetchingNextPage}
                  pendingLabel={SUGGESTION_TEXTS.loading}
                  onClick={() => void loadMore()}
                  className="max-md:h-11 max-md:w-full"
                >
                  {SUGGESTION_TEXTS.loadMore}
                </PendingButton>
              ) : null}
            </div>
          ) : null}
        </div>
      )}
      <Form form={barForm} onSubmit={submit} warnOnLeave={false}>
        <FormActions
          submitLabel={linkButtonText(chosen.size)}
          pendingLabel={SUGGESTION_TEXTS.linking}
          cancelLabel={SUGGESTION_TEXTS.cancel}
          onCancel={cancel}
          submitDisabled={chosen.size === 0}
          summary={
            <div className="flex flex-col gap-1">
              <p className="text-sm tabular-nums">{counter}</p>
              {full ? <p className="text-sm text-muted-foreground">{SUGGESTION_TEXTS.max}</p> : null}
              {chosen.size > 0 ? (
                <Button type="button" variant="link" size="sm" className="self-start px-0" onClick={() => setSelected(new Set())}>
                  {SUGGESTION_TEXTS.clear}
                </Button>
              ) : null}
              <p role="status" className="sr-only">
                {politeCounter}
              </p>
            </div>
          }
        />
      </Form>
      <DiscardSelectionDialog
        open={discarding}
        onOpenChange={setDiscarding}
        count={chosen.size}
        onConfirm={() => router.push(serviceContractPath(contract.id))}
      />
    </div>
  );
}

function DiscardSelectionDialog({
  open,
  onOpenChange,
  count,
  onConfirm,
}: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  count: number;
  onConfirm: () => void;
}) {
  return (
    <ConfirmDialog
      open={open}
      onOpenChange={onOpenChange}
      title={SUGGESTION_TEXTS.discardTitle}
      description={count === 1 ? "Você marcou 1 ticket. Ele não será vinculado." : `Você marcou ${formatCount(count)} tickets. Eles não serão vinculados.`}
      confirmLabel={SUGGESTION_TEXTS.discard}
      cancelLabel={SUGGESTION_TEXTS.keepChoosing}
      onConfirm={onConfirm}
    />
  );
}

type RowProps = {
  row: TicketSummary;
  checked: boolean;
  disabled: boolean;
  refusal: string | null;
  drying: boolean;
  perPoint: boolean;
  canTickets: boolean;
  onToggle: (row: TicketSummary, event?: MouseEvent) => void;
};

function RowMarks({ row, drying }: { row: TicketSummary; drying: boolean }) {
  if (!drying || !isNotBillable(moistureOf(row))) return null;
  return (
    <span className="flex flex-col items-start gap-1">
      <NotBillableBadge />
      <span className="text-sm text-muted-foreground">{MOISTURE_TEXTS.fixFirst}</span>
    </span>
  );
}

function RefusalLine({ id, message }: { id: string; message: string }) {
  return (
    <span id={id} className="flex items-center gap-1 text-sm text-destructive">
      <XCircle aria-hidden="true" className="size-4 shrink-0" />
      {message}
    </span>
  );
}

function SelectBox({ row, checked, disabled, refusal, onToggle }: Pick<RowProps, "row" | "checked" | "disabled" | "refusal" | "onToggle">) {
  return (
    <Checkbox
      id={`selecionar-${row.id}`}
      aria-label={`Selecionar o ticket ${row.scale_code}`}
      aria-describedby={refusal ? `recusa-${row.id}` : undefined}
      checked={checked}
      disabled={disabled}
      onClick={(event) => {
        event.preventDefault();
        onToggle(row, event);
      }}
      className="max-md:size-6"
    />
  );
}

function SuggestionRow(props: RowProps) {
  const { row, refusal, drying, perPoint, canTickets } = props;
  return (
    <TableRow data-state={props.checked ? "selected" : undefined}>
      <TableCell className="w-12">
        <SelectBox {...props} />
      </TableCell>
      <TableCell>
        <span className="flex flex-col items-start gap-1">
          <TicketCode id={row.id} code={row.scale_code} canOpen={canTickets} newTab />
          {refusal ? <RefusalLine id={`recusa-${row.id}`} message={refusal} /> : null}
        </span>
      </TableCell>
      <TableCell>
        <DateTime value={row.second_weighing_at} />
      </TableCell>
      <TableCell className="text-right">
        <KilosOverSacks grams={row.net_weight_kg * 1000} />
      </TableCell>
      <TableCell className="text-right">
        <KilosOverSacks grams={row.final_weight_grams} />
      </TableCell>
      {drying ? (
        <TableCell>
          <span className="flex flex-col items-start gap-1">
            <MoistureCell ticket={row} perPoint={perPoint} billed={false} />
            <RowMarks row={row} drying={drying} />
          </span>
        </TableCell>
      ) : null}
    </TableRow>
  );
}

function SuggestionItem(props: RowProps) {
  const { row, refusal, drying, perPoint, canTickets } = props;
  return (
    <li className="flex items-start gap-3 p-3">
      <span className="flex size-11 shrink-0 items-center justify-center">
        <SelectBox {...props} />
      </span>
      <span className="flex min-w-0 flex-col gap-1">
        <span className="flex flex-wrap items-center gap-2">
          <TicketCode id={row.id} code={row.scale_code} canOpen={canTickets} newTab />
          <DateTime value={row.second_weighing_at} className="text-sm" />
        </span>
        <span className="text-sm text-muted-foreground">
          {`${formatQuantity(row.net_weight_kg * 1000, "kg")}${row.final_weight_grams !== null ? ` · ${formatQuantity(row.final_weight_grams, "kg")}` : ""}`}
        </span>
        {drying ? <MoistureCell ticket={row} perPoint={perPoint} billed={false} /> : null}
        <RowMarks row={row} drying={drying} />
        {refusal ? <RefusalLine id={`recusa-m-${row.id}`} message={refusal} /> : null}
      </span>
    </li>
  );
}

function Loader({ id }: { id: string }) {
  const contract = useServiceContract(id);
  if (isForbidden(contract.error)) return <ForbiddenState />;
  if (isNotFound(contract.error)) return <NotFoundState listName="contratos de serviço" listHref={SERVICE_CONTRACTS_PATH} />;
  if (contract.isPending) {
    return (
      <div className="mx-auto w-full max-w-6xl">
        <TitleSkeleton />
        <BlocksSkeleton blocks={3} />
      </div>
    );
  }
  if (!contract.data) {
    return (
      <div className="mx-auto w-full max-w-6xl">
        <ErrorAlert message={errorMessage(contract.error)} onRetry={() => void contract.refetch()} />
      </div>
    );
  }
  return <SuggestionsView contract={contract.data} />;
}

function Gate({ id }: { id: string }) {
  const canUpdate = useCan("service_contract:update");
  return canUpdate ? <Loader id={id} /> : <ForbiddenState />;
}

export function TicketSuggestionsPage({ id }: { id: string }) {
  return (
    <GrainMerchantOnly>
      <Gate id={id} />
    </GrainMerchantOnly>
  );
}
