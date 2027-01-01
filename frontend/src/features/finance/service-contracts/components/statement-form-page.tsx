"use client";

import { useQueryClient } from "@tanstack/react-query";
import { Ban, CircleAlert, Info, Link2, Link2Off, Receipt, TriangleAlert, XCircle } from "lucide-react";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { useRef, useState, type ReactNode } from "react";
import { useForm } from "react-hook-form";

import { DataTablePagination } from "@/components/shared/data-table-pagination";
import { DateInput } from "@/components/shared/date-input";
import { DocumentTitle } from "@/components/shared/document-title";
import { Form } from "@/components/shared/form";
import { FormActions } from "@/components/shared/form-actions";
import { EmptyState } from "@/components/shared/empty-state";
import { ErrorAlert } from "@/components/shared/error-state";
import { FieldErrorMessage } from "@/components/shared/form-field";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { DateTime, Money } from "@/components/shared/formatted-values";
import { GrainMerchantOnly } from "@/components/shared/grain-merchant-only";
import { NotFoundState } from "@/components/shared/not-found-state";
import { PageBreadcrumb } from "@/components/shared/page-breadcrumb";
import { PageHeader } from "@/components/shared/page-header";
import { PendingButton } from "@/components/shared/pending-button";
import { ChoiceOption } from "@/components/shared/radio-field";
import { StatusBadge } from "@/components/shared/status-badge";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Field, FieldLabel, FieldLegend, FieldSet } from "@/components/ui/field";
import { RadioGroup } from "@/components/ui/radio-group";
import { Skeleton } from "@/components/ui/skeleton";
import { useCan, useIsOwner } from "@/lib/account/active-company-context";
import { NETWORK_ERROR_MESSAGE, errorMessage, isApiError, isNetworkError } from "@/lib/api/api-error";
import { sayReadError } from "@/lib/api/say-read-error";
import { DATE_MESSAGES } from "@/lib/form-schemas";
import { formatCalendarDate, formatCount, formatMoney } from "@/lib/formatters";
import { notify } from "@/lib/notify";
import { todayInBrasilia } from "@/lib/period";
import { formatQuantity } from "@/lib/units";
import { isCalendarDate } from "@/lib/validators";

import { useCategories } from "../../api/categories";
import { BlocksSkeleton, TitleSkeleton } from "../../components/detail-parts";
import { CategorySelect } from "../../components/category-select";
import { isForbidden, isNotFound } from "../../lib/page-errors";
import { usePoliteText } from "../../lib/use-polite-text";
import {
  refreshContract,
  usePreviewStatement,
  useRegisterStatement,
  useServiceContract,
  useTicketLinks,
} from "../api/service-contracts";
import type { PreviewStatementBody, ServiceContract, ServiceTicketLink, StatementFlag, StatementPreview } from "../api/types";
import {
  DISCOUNT_CODES_PATH,
  SERVICE_CONTRACTS_PATH,
  basisLabel,
  clientOf,
  dueDateOf,
  fullName,
  hasDrying,
  hasPointLine,
  moistureOf,
  moistureText,
  paymentTermsOf,
  productLine,
  serviceContractPath,
  statementPath,
  suggestionsPath,
  ticketBasisGrams,
  ticketFixPath,
  ticketPath,
  ticketsText,
} from "../lib/names";
import { BilledBadge, NotBillableBadge } from "./service-badges";
import { ReopenServiceContractDialog } from "./service-contract-dialogs";
import { StatementItemsTable, TakeOutButton, billedGrams } from "./statement-items-table";
import { TicketCode } from "./ticket-parts";

export const STATEMENT_FORM_TEXTS = {
  crumb: "Gerar medição",
  what: "O que cobrar",
  byPeriod: "Por período",
  byPeriodLine: "Os tickets vinculados e ainda não cobrados, pesados no período.",
  byTickets: "Tickets escolhidos",
  byTicketsLine: "Você marca os tickets desta medição.",
  from: "De",
  until: "Até",
  periodLine: "Entram os tickets vinculados e ainda não cobrados, pesados nesse período.",
  fromRequired: "Informe a data inicial.",
  untilRequired: "Informe a data final.",
  untilBefore: "A data final não pode ser antes da inicial.",
  pickOne: "Escolha pelo menos um ticket.",
  pickMax: "Escolha no máximo 500 tickets.",
  onlyUnbilled: "Só não cobrados",
  selectPage: "Selecionar os não cobrados desta página",
  billedHidden: "Já cobrado: não pode ser escolhido",
  calculate: "Calcular prévia",
  calculating: "Calculando…",
  recalculate: "Calcular de novo",
  recalculating: "Recalculando…",
  preview: "Prévia",
  fresh: "Calculada agora. Ainda não foi cobrado nada.",
  stale: "Desatualizada",
  staleAlert: "Você mudou a escolha. Calcule a prévia de novo.",
  staleAnnounce: "A prévia está desatualizada.",
  truncated:
    "A medição pega no máximo 500 tickets por vez, pela data de pesagem. Há mais tickets neste período: confirme esta e gere outra medição para o resto.",
  zero: "O total é R$ 0,00. A medição é registrada e não cria conta a receber.",
  nothingTitle: "Nenhum ticket para cobrar",
  suggest: "Sugerir tickets",
  outTitle: "Ficaram de fora",
  outLine:
    "Estes tickets não entram nesta medição, em nenhum serviço. Corrija o motivo e calcule de novo, ou deixe-os para depois.",
  includeBack: "Voltar a incluir",
  confirmTitle: "Confirmar",
  issuedOn: "Data da medição",
  issuedRequired: "Informe a data da medição.",
  issuedFuture: "A data da medição não pode ser no futuro.",
  category: "Categoria da receita",
  categoryRequired: "Escolha a categoria da receita.",
  confirm: "Confirmar medição",
  confirming: "Confirmando…",
  cancel: "Cancelar",
  done: "Medição confirmada.",
  redo: "Refazer a prévia",
  back: "Voltar ao contrato",
  reopen: "Reabrir contrato",
  closed:
    "Este contrato de serviço está encerrado e não aceita novas medições. Para cobrar de novo, o dono precisa reabrir o contrato.",
  noLinksTitle: "Nenhum ticket vinculado",
  noLinksText: "Vincule os tickets do cliente antes de gerar a medição.",
  seeTicket: "Ver ticket",
  fixTicket: "Corrigir ticket",
  discountCodes: "Ver códigos de desconto",
  removedTicket: "Ticket removido",
};

const FLAG_TEXTS: Record<string, { badge: string; text: string; variant: "destructive" | "warning" | "outline"; icon: typeof Ban }> = {
  ticket_not_linkable: {
    badge: "Não pode ser cobrado",
    text: "Confira se o ticket é uma entrada lançada no estoque, com peso, do cliente e do produto do contrato.",
    variant: "destructive",
    icon: XCircle,
  },
  ticket_not_linked: {
    badge: "Fora do contrato",
    text: "Este ticket não está vinculado a este contrato de serviço.",
    variant: "warning",
    icon: Link2Off,
  },
  ticket_billed: {
    badge: "Já cobrado",
    text: "Este ticket já foi cobrado em uma medição.",
    variant: "outline",
    icon: Receipt,
  },
  ticket_without_moisture: {
    badge: "Sem umidade",
    text: "Este ticket não tem umidade medida, ou o desconto não estava marcado como umidade quando ele chegou. Marque o código em Descontos da balança, valendo também para os já recebidos, ou corrija o ticket na balança.",
    variant: "warning",
    icon: TriangleAlert,
  },
  ticket_moisture_ambiguous: {
    badge: "Não cobrável",
    text: "Não foi possível ler a umidade deste ticket: há mais de um desconto marcado como umidade ou o valor está fora de 0 a 100%. Corrija na balança para cobrar a secagem.",
    variant: "warning",
    icon: Ban,
  },
};

const TICKET_CODES = ["ticket_not_linkable", "ticket_not_linked", "ticket_billed", "ticket_without_moisture", "ticket_moisture_ambiguous"];
const MAX_TICKETS = 500;
const LINKS_PER_PAGE = 100;

export function previewAnnouncement(preview: StatementPreview): string {
  const tickets = new Set(preview.items.map((item) => item.ticket_id)).size;
  const out = preview.flagged.length === 1 ? "1 ficou de fora" : `${formatCount(preview.flagged.length)} ficaram de fora`;
  return `Prévia calculada: ${ticketsText(tickets)}, ${formatMoney(preview.total)}. ${out}.`;
}

export function echoLine(contract: ServiceContract, total: number, issuedOn: string): string {
  if (total === 0) return "Com total de R$ 0,00 não é criada conta a receber.";
  const due = dueDateOf(paymentTermsOf(contract), issuedOn);
  if (!isCalendarDate(due)) return "";
  return `A conta a receber de ${clientOf(contract)}, de ${formatMoney(total)}, vence em ${formatCalendarDate(due)}.`;
}

function defaultUntil(contract: ServiceContract, today: string): string {
  return contract.delivery_until < today ? contract.delivery_until : today;
}

function defaultCategoryName(contract: ServiceContract): string | null {
  if (contract.lines.length !== 1) return null;
  const line = contract.lines[0];
  if (line?.service_type === "cleaning") return "Receita de limpeza";
  if (line?.service_type === "drying") return "Receita de secagem";
  return null;
}

type Mode = "period" | "tickets";

type ConfirmError =
  | { kind: "changed"; message: string }
  | { kind: "ticket"; message: string; code: string | null }
  | { kind: "closed"; message: string }
  | { kind: "plain"; message: string };

function FlagList({ flags }: { flags: readonly StatementFlag[] }) {
  const canTickets = useCan("ticket:read");
  const canFix = useCan("ticket:update");
  const canCodes = useCan("discount_alias:read");
  return (
    <section aria-labelledby="ficaram-de-fora" className="flex flex-col gap-2">
      <h3 id="ficaram-de-fora" className="text-base font-semibold">
        {`${STATEMENT_FORM_TEXTS.outTitle} (${flags.length})`}
      </h3>
      <p className="text-sm text-muted-foreground">{STATEMENT_FORM_TEXTS.outLine}</p>
      <ul className="flex flex-col divide-y surface">
        {flags.map((flag) => {
          const text = FLAG_TEXTS[flag.code] ?? { badge: flag.code, text: "", variant: "outline" as const, icon: CircleAlert };
          const code = flag.scale_code;
          const name = code ? `Ticket ${code}` : "Ticket";
          const moisture = flag.code === "ticket_without_moisture" || flag.code === "ticket_moisture_ambiguous";
          return (
            <li key={`${flag.ticket_id}-${flag.code}`} className="flex flex-col gap-2 p-3 md:flex-row md:items-center md:justify-between">
              <span className="flex flex-col gap-1">
                <span className="flex flex-wrap items-center gap-2">
                  <span className="font-medium tabular-nums">{name}</span>
                  <StatusBadge variant={text.variant} icon={text.icon} label={text.badge} />
                </span>
                <span className="text-sm text-muted-foreground">{text.text}</span>
              </span>
              <span className="flex flex-wrap gap-2">
                {canTickets && code && flag.code !== "ticket_billed" && !(flag.code === "ticket_without_moisture") ? (
                  <Button asChild variant="outline" size="sm">
                    <Link href={ticketPath(flag.ticket_id)} target="_blank" rel="noopener" aria-label={`${STATEMENT_FORM_TEXTS.seeTicket} ${code}`}>
                      {STATEMENT_FORM_TEXTS.seeTicket}
                    </Link>
                  </Button>
                ) : null}
                {moisture && canFix && code ? (
                  <Button asChild variant="outline" size="sm">
                    <Link href={ticketFixPath(flag.ticket_id)} target="_blank" rel="noopener" aria-label={`Corrigir o ticket ${code}`}>
                      {STATEMENT_FORM_TEXTS.fixTicket}
                    </Link>
                  </Button>
                ) : null}
                {moisture && canCodes ? (
                  <Button asChild variant="link" size="sm">
                    <Link href={DISCOUNT_CODES_PATH}>{STATEMENT_FORM_TEXTS.discountCodes}</Link>
                  </Button>
                ) : null}
              </span>
            </li>
          );
        })}
      </ul>
    </section>
  );
}

function TicketPicker({
  contract,
  selected,
  onChange,
  error,
}: {
  contract: ServiceContract;
  selected: ReadonlySet<string>;
  onChange: (next: ReadonlySet<string>) => void;
  error: string | null;
}) {
  const canTickets = useCan("ticket:read");
  const [page, setPage] = useState(1);
  const [onlyUnbilled, setOnlyUnbilled] = useState(true);
  const links = useTicketLinks(contract.id, {
    page,
    per_page: LINKS_PER_PAGE,
    ...(onlyUnbilled ? { billed: false } : {}),
  });
  const rows = links.data?.data ?? [];
  const total = links.data?.meta.total ?? 0;
  const selectable = rows.filter((row) => row.statement_id === null);
  const drying = hasDrying(contract);
  const toggle = (row: ServiceTicketLink) => {
    const next = new Set(selected);
    if (next.has(row.ticket_id)) next.delete(row.ticket_id);
    else if (next.size < MAX_TICKETS) next.add(row.ticket_id);
    onChange(next);
  };
  const allPage = selectable.length > 0 && selectable.every((row) => selected.has(row.ticket_id));
  const togglePage = () => {
    const next = new Set(selected);
    if (allPage) for (const row of selectable) next.delete(row.ticket_id);
    else for (const row of selectable) if (next.size < MAX_TICKETS) next.add(row.ticket_id);
    onChange(next);
  };
  return (
    <div className="flex flex-col gap-3">
      <label className="flex min-h-11 items-center gap-3 text-sm">
        <Checkbox
          checked={onlyUnbilled}
          onCheckedChange={(checked) => {
            setOnlyUnbilled(checked === true);
            setPage(1);
          }}
        />
        {STATEMENT_FORM_TEXTS.onlyUnbilled}
      </label>
      <p className="text-sm tabular-nums" aria-live="polite">{`${formatCount(selected.size)} selecionados`}</p>
      {links.isPending ? (
        <Skeleton className="h-24 w-full" />
      ) : links.error ? (
        <ErrorAlert message={errorMessage(links.error)} onRetry={() => void links.refetch()} />
      ) : (
        <ul className="divide-y surface" aria-busy={links.isFetching}>
          <li className="flex items-center gap-3 p-3">
            <Checkbox
              aria-label={STATEMENT_FORM_TEXTS.selectPage}
              checked={allPage ? true : selectable.some((row) => selected.has(row.ticket_id)) ? "indeterminate" : false}
              disabled={selectable.length === 0}
              onCheckedChange={togglePage}
            />
            <span className="text-sm font-medium">{STATEMENT_FORM_TEXTS.selectPage}</span>
          </li>
          {rows.map((row) => {
            const billed = row.statement_id !== null;
            const code = row.ticket?.scale_code ?? STATEMENT_FORM_TEXTS.removedTicket;
            const moisture = row.ticket ? moistureOf(row.ticket) : null;
            return (
              <li key={row.id} className="flex flex-wrap items-center gap-3 p-3">
                <Checkbox
                  aria-label={`Selecionar o ticket ${code}`}
                  checked={selected.has(row.ticket_id)}
                  disabled={billed || (!selected.has(row.ticket_id) && selected.size >= MAX_TICKETS)}
                  onCheckedChange={() => toggle(row)}
                  className="max-md:size-6"
                />
                {row.ticket ? <TicketCode id={row.ticket_id} code={row.ticket.scale_code} canOpen={canTickets} newTab /> : <span>{code}</span>}
                {row.ticket ? <DateTime value={row.ticket.second_weighing_at} className="text-sm" /> : null}
                {row.ticket ? (
                  <span className="text-sm tabular-nums">{formatQuantity(ticketBasisGrams(row.ticket, contract.billing_basis), "kg")}</span>
                ) : null}
                {drying && moisture && moisture.kind !== "none" && "value" in moisture && moisture.value ? (
                  <span className="text-sm tabular-nums">{moistureText(moisture.value)}</span>
                ) : null}
                {billed ? (
                  <>
                    <BilledBadge />
                    <span className="sr-only">{STATEMENT_FORM_TEXTS.billedHidden}</span>
                  </>
                ) : moisture && (moisture.kind === "many" || moisture.kind === "out-of-range") && drying ? (
                  <NotBillableBadge />
                ) : null}
              </li>
            );
          })}
        </ul>
      )}
      {total > LINKS_PER_PAGE ? (
        <DataTablePagination
          page={page}
          perPage={LINKS_PER_PAGE}
          total={total}
          pageSizes={[LINKS_PER_PAGE]}
          onPageChange={setPage}
          onPerPageChange={() => undefined}
        />
      ) : null}
      {error ? <FieldErrorMessage id="tickets-erro" message={error} /> : null}
    </div>
  );
}

function StatementForm({ contract }: { contract: ServiceContract }) {
  const router = useRouter();
  const queryClient = useQueryClient();
  const canSuggest = useCan("service_contract:update");
  const isOwner = useIsOwner();
  const canTickets = useCan("ticket:read");
  const [today] = useState(() => todayInBrasilia());
  const [mode, setMode] = useState<Mode>("period");
  const [from, setFrom] = useState(contract.delivery_from);
  const [until, setUntil] = useState(defaultUntil(contract, today));
  const [selected, setSelected] = useState<ReadonlySet<string>>(() => new Set());
  const [fieldErrors, setFieldErrors] = useState<Record<string, string>>({});
  const [preview, setPreview] = useState<StatementPreview | null>(null);
  const [request, setRequest] = useState<PreviewStatementBody | null>(null);
  const [stale, setStale] = useState(false);
  const [takenOut, setTakenOut] = useState<ReadonlySet<string>>(() => new Set());
  const [totalChange, setTotalChange] = useState<{ before: number; now: number } | null>(null);
  const [previewError, setPreviewError] = useState<unknown>(null);
  const [announcement, setAnnouncement] = useState("");
  const [issuedOn, setIssuedOn] = useState(today);
  const [categoryId, setCategoryId] = useState<string | null>(null);
  const [categoryTouched, setCategoryTouched] = useState(false);
  const [confirmError, setConfirmError] = useState<ConfirmError | null>(null);
  const [reopening, setReopening] = useState(false);
  const previewHeading = useRef<HTMLHeadingElement>(null);
  const previewMutation = usePreviewStatement();
  const register = useRegisterStatement();
  const barForm = useForm<Record<string, never>>();
  const categories = useCategories({ kind: "income", per_page: 100 });
  const suggestedName = defaultCategoryName(contract);
  const suggestedCategory =
    suggestedName && !categoryTouched
      ? ((categories.data?.data ?? []).find((each) => each.name === suggestedName && each.deleted_at === null)?.id ?? null)
      : null;
  const chosenCategory = categoryTouched ? categoryId : (categoryId ?? suggestedCategory);
  const politeTotal = usePoliteText(preview ? formatMoney(preview.total) : "");

  const markStale = () => {
    if (preview && !stale) {
      setStale(true);
      setAnnouncement(STATEMENT_FORM_TEXTS.staleAnnounce);
    }
  };

  const validateChoice = (): PreviewStatementBody | null => {
    const errors: Record<string, string> = {};
    if (mode === "period") {
      if (from.trim() === "") errors.from = STATEMENT_FORM_TEXTS.fromRequired;
      else if (!isCalendarDate(from)) errors.from = DATE_MESSAGES.invalid;
      if (until.trim() === "") errors.until = STATEMENT_FORM_TEXTS.untilRequired;
      else if (!isCalendarDate(until)) errors.until = DATE_MESSAGES.invalid;
      else if (isCalendarDate(from) && until < from) errors.until = STATEMENT_FORM_TEXTS.untilBefore;
    } else if (selected.size === 0) errors.ticket_ids = STATEMENT_FORM_TEXTS.pickOne;
    else if (selected.size > MAX_TICKETS) errors.ticket_ids = STATEMENT_FORM_TEXTS.pickMax;
    setFieldErrors(errors);
    if (Object.keys(errors).length > 0) return null;
    return mode === "period"
      ? { service_contract_id: contract.id, from, until }
      : { service_contract_id: contract.id, ticket_ids: [...selected] };
  };

  const calculate = async (body: PreviewStatementBody | null, { recalculation = false } = {}) => {
    if (!body) return;
    setPreviewError(null);
    const before = preview?.total ?? null;
    try {
      const result = await previewMutation.mutateAsync(body);
      setPreview(result);
      setRequest(body);
      setStale(false);
      setConfirmError(null);
      setTotalChange(recalculation && before !== null && before !== result.total ? { before, now: result.total } : null);
      setAnnouncement(previewAnnouncement(result));
      window.setTimeout(() => previewHeading.current?.focus(), 0);
    } catch (error) {
      if (isApiError(error) && error.status === 422 && error.field && ["from", "until", "ticket_ids"].includes(error.field)) {
        setFieldErrors({ [error.field]: error.message });
        return;
      }
      setPreviewError(error);
    }
  };

  const takeOut = (ticketId: string) => {
    if (!preview) return;
    const next = new Set(takenOut);
    next.add(ticketId);
    setTakenOut(next);
    const ids = preview.billable_ticket_ids.filter((id) => !next.has(id));
    setMode("tickets");
    setSelected(new Set(ids));
    void calculate({ service_contract_id: contract.id, ticket_ids: ids }, { recalculation: true });
  };

  const includeBack = () => {
    if (!preview) return;
    const ids = [...new Set([...preview.billable_ticket_ids, ...takenOut])];
    setTakenOut(new Set());
    setSelected(new Set(ids));
    void calculate({ service_contract_id: contract.id, ticket_ids: ids }, { recalculation: true });
  };

  const confirmErrors = (): Record<string, string> => {
    const errors: Record<string, string> = {};
    if (issuedOn.trim() === "") errors.issued_on = STATEMENT_FORM_TEXTS.issuedRequired;
    else if (!isCalendarDate(issuedOn)) errors.issued_on = DATE_MESSAGES.invalid;
    else if (issuedOn > today) errors.issued_on = STATEMENT_FORM_TEXTS.issuedFuture;
    if (!chosenCategory) errors.category_id = STATEMENT_FORM_TEXTS.categoryRequired;
    return errors;
  };

  const codeOf = (ticketId: string | null) =>
    preview?.items.find((item) => item.ticket_id === ticketId)?.scale_code ??
    preview?.flagged.find((flag) => flag.ticket_id === ticketId)?.scale_code ??
    null;

  const confirm = async () => {
    if (!preview || stale) return;
    const errors = confirmErrors();
    setFieldErrors(errors);
    if (Object.keys(errors).length > 0 || !chosenCategory) return;
    setConfirmError(null);
    try {
      const statement = await register.mutateAsync({
        service_contract_id: contract.id,
        contract_version: preview.contract_version,
        ticket_ids: preview.billable_ticket_ids,
        issued_on: issuedOn,
        category_id: chosenCategory,
        total: preview.total,
      });
      notify.success(STATEMENT_FORM_TEXTS.done);
      router.push(statementPath(contract.id, statement.id));
    } catch (error) {
      if (isNetworkError(error)) {
        setConfirmError({ kind: "plain", message: NETWORK_ERROR_MESSAGE });
        return;
      }
      if (!isApiError(error)) throw error;
      if (error.status === 403) {
        notify.error(error.message);
        return;
      }
      if (error.code === "statement_changed") {
        setConfirmError({ kind: "changed", message: error.message });
        return;
      }
      if (TICKET_CODES.includes(error.code)) {
        const ticketId = typeof error.details.ticket_id === "string" ? error.details.ticket_id : null;
        setConfirmError({ kind: "ticket", message: error.message, code: codeOf(ticketId) });
        return;
      }
      if (error.code === "service_contract_closed") {
        setConfirmError({ kind: "closed", message: error.message });
        return;
      }
      if (error.status === 422 && (error.field === "issued_on" || error.field === "category_id")) {
        setFieldErrors({ [error.field]: error.message });
        return;
      }
      if (error.code === "category_kind_mismatch") {
        setFieldErrors({ category_id: error.message });
        return;
      }
      setConfirmError({ kind: "plain", message: error.message });
    }
  };

  const redo = () => void calculate(request, { recalculation: true });

  const billable = preview ? preview.billable_ticket_ids.length : 0;
  const ticketsInPreview = preview ? new Set(preview.items.map((item) => item.ticket_id)).size : 0;
  const serviceTypes = contract.lines.map((line) => line.service_type);
  const canConfirm = preview !== null && !stale && billable > 0 && !previewMutation.isPending;
  const calcPrimary = !preview || stale;
  const reopenButton = isOwner ? (
    <Button type="button" variant="outline" className="text-foreground" onClick={() => setReopening(true)}>
      {STATEMENT_FORM_TEXTS.reopen}
    </Button>
  ) : null;

  const confirmAlert = (() => {
    if (!confirmError) return null;
    const redoButton = (
      <Button type="button" variant="outline" className="text-foreground" onClick={redo}>
        {STATEMENT_FORM_TEXTS.redo}
      </Button>
    );
    let body: ReactNode;
    if (confirmError.kind === "changed") body = <><p>{confirmError.message}</p>{redoButton}</>;
    else if (confirmError.kind === "ticket") {
      body = (
        <>
          <p>{`${confirmError.code ? `O ticket ${confirmError.code}` : "Um ticket da prévia"}: ${confirmError.message} Confira as medições do contrato e refaça a prévia.`}</p>
          {redoButton}
        </>
      );
    } else if (confirmError.kind === "closed") {
      body = (
        <>
          <p>{confirmError.message}</p>
          <div className="flex flex-wrap gap-2">
            <Button asChild variant="outline" className="text-foreground">
              <Link href={serviceContractPath(contract.id)}>{STATEMENT_FORM_TEXTS.back}</Link>
            </Button>
            {reopenButton}
          </div>
        </>
      );
    } else body = <p>{confirmError.message}</p>;
    return (
      <Alert variant="destructive" role="alert">
        <CircleAlert aria-hidden="true" />
        <AlertDescription className="flex flex-col items-start gap-3">{body}</AlertDescription>
      </Alert>
    );
  })();

  return (
    <div className="flex flex-col gap-8">
      <p aria-live="polite" className="sr-only">
        {announcement}
      </p>
      <section aria-labelledby="o-que-cobrar" className="flex flex-col gap-4">
        <h2 id="o-que-cobrar" className="text-lg font-semibold">{`1. ${STATEMENT_FORM_TEXTS.what}`}</h2>
        <FieldSet className="gap-2">
          <FieldLegend className="sr-only">{STATEMENT_FORM_TEXTS.what}</FieldLegend>
          <RadioGroup
            value={mode}
            onValueChange={(value) => {
              setMode(value === "tickets" ? "tickets" : "period");
              setFieldErrors({});
              markStale();
            }}
            className="gap-2 md:grid-cols-2"
          >
            <ChoiceOption option={{ value: "period", label: STATEMENT_FORM_TEXTS.byPeriod, description: STATEMENT_FORM_TEXTS.byPeriodLine }} />
            <ChoiceOption option={{ value: "tickets", label: STATEMENT_FORM_TEXTS.byTickets, description: STATEMENT_FORM_TEXTS.byTicketsLine }} />
          </RadioGroup>
        </FieldSet>
        {mode === "period" ? (
          <div className="flex flex-col gap-2">
            <div className="grid grid-cols-1 gap-4 *:min-w-0 md:grid-cols-[1fr_1fr_auto] md:items-end">
              <Field data-invalid={fieldErrors.from ? true : undefined}>
                <FieldLabel htmlFor="medicao-de">{STATEMENT_FORM_TEXTS.from}</FieldLabel>
                <DateInput
                  id="medicao-de"
                  value={from}
                  aria-invalid={fieldErrors.from ? true : undefined}
                  aria-describedby={fieldErrors.from ? "medicao-de-erro" : undefined}
                  onChange={(next) => {
                    setFrom(next);
                    markStale();
                  }}
                />
                {fieldErrors.from ? <FieldErrorMessage id="medicao-de-erro" message={fieldErrors.from} /> : null}
              </Field>
              <Field data-invalid={fieldErrors.until ? true : undefined}>
                <FieldLabel htmlFor="medicao-ate">{STATEMENT_FORM_TEXTS.until}</FieldLabel>
                <DateInput
                  id="medicao-ate"
                  value={until}
                  aria-invalid={fieldErrors.until ? true : undefined}
                  aria-describedby={fieldErrors.until ? "medicao-ate-erro" : undefined}
                  onChange={(next) => {
                    setUntil(next);
                    markStale();
                  }}
                />
                {fieldErrors.until ? <FieldErrorMessage id="medicao-ate-erro" message={fieldErrors.until} /> : null}
              </Field>
            </div>
            <p className="text-sm text-muted-foreground">{STATEMENT_FORM_TEXTS.periodLine}</p>
          </div>
        ) : (
          <TicketPicker
            contract={contract}
            selected={selected}
            onChange={(next) => {
              setSelected(next);
              markStale();
            }}
            error={fieldErrors.ticket_ids ?? null}
          />
        )}
        <PendingButton
          type="button"
          variant={calcPrimary ? "default" : "outline"}
          pending={previewMutation.isPending}
          pendingLabel={takenOut.size > 0 && preview ? STATEMENT_FORM_TEXTS.recalculating : STATEMENT_FORM_TEXTS.calculating}
          onClick={() => void calculate(validateChoice(), { recalculation: preview !== null })}
          className="self-start max-md:w-full"
        >
          {STATEMENT_FORM_TEXTS.calculate}
        </PendingButton>
      </section>

      {previewError ? (
        <ErrorAlert message={errorMessage(previewError)} onRetry={() => void calculate(request ?? validateChoice())} />
      ) : null}

      {preview || previewMutation.isPending ? (
        <section aria-labelledby="previa" aria-busy={previewMutation.isPending} className="flex flex-col gap-4">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <h2 id="previa" ref={previewHeading} tabIndex={-1} className="flex items-center gap-2 text-lg font-semibold focus-visible:outline-none">
              {`2. ${STATEMENT_FORM_TEXTS.preview}`}
              {stale ? <StatusBadge variant="warning" icon={TriangleAlert} label={STATEMENT_FORM_TEXTS.stale} /> : null}
            </h2>
            {preview && !stale ? <span className="text-sm text-muted-foreground">{STATEMENT_FORM_TEXTS.fresh}</span> : null}
          </div>
          {stale ? (
            <Alert id="previa-desatualizada" variant="info" role="status">
              <Info aria-hidden="true" />
              <AlertDescription>{STATEMENT_FORM_TEXTS.staleAlert}</AlertDescription>
            </Alert>
          ) : null}
          {totalChange ? (
            <Alert variant="info" role="status">
              <Info aria-hidden="true" />
              <AlertDescription>{`O total mudou de ${formatMoney(totalChange.before)} para ${formatMoney(totalChange.now)}. Confira e confirme de novo.`}</AlertDescription>
            </Alert>
          ) : null}
          {previewMutation.isPending && !preview ? (
            <Skeleton className="h-40 w-full" />
          ) : preview ? (
            <div className={stale ? "flex flex-col gap-4 opacity-60" : "flex flex-col gap-4"}>
              <p className="tabular-nums">
                {`${ticketsText(ticketsInPreview)} · `}
                <span title={formatQuantity(billedGrams(preview.items), "kg")}>{formatQuantity(billedGrams(preview.items), "sc")}</span>
                {" · "}
                <Money value={preview.total} />
              </p>
              {takenOut.size > 0 ? (
                <div className="flex flex-wrap items-center gap-2">
                  <span className="rounded-full border px-3 py-1 text-sm">{takenOut.size === 1 ? "Você tirou 1 ticket desta medição" : `Você tirou ${formatCount(takenOut.size)} tickets desta medição`}</span>
                  <Button type="button" variant="link" size="sm" onClick={includeBack}>
                    {STATEMENT_FORM_TEXTS.includeBack}
                  </Button>
                </div>
              ) : null}
              {preview.total === 0 && billable > 0 ? (
                <Alert variant="info">
                  <Info aria-hidden="true" />
                  <AlertDescription>{STATEMENT_FORM_TEXTS.zero}</AlertDescription>
                </Alert>
              ) : null}
              {preview.truncated ? (
                <Alert variant="info">
                  <Info aria-hidden="true" />
                  <AlertDescription>{STATEMENT_FORM_TEXTS.truncated}</AlertDescription>
                </Alert>
              ) : null}
              {billable === 0 ? (
                <EmptyState
                  icon={Receipt}
                  title={STATEMENT_FORM_TEXTS.nothingTitle}
                  description={`Nenhum ticket vinculado e ainda não cobrado foi encontrado ${request?.ticket_ids ? "na escolha" : "no período"}. Confira o período ou vincule mais tickets.`}
                  action={
                    canSuggest ? (
                      <Button asChild variant="outline">
                        <Link href={suggestionsPath(contract.id)}>{STATEMENT_FORM_TEXTS.suggest}</Link>
                      </Button>
                    ) : undefined
                  }
                  headingLevel={3}
                />
              ) : (
                <StatementItemsTable
                  items={preview.items}
                  total={preview.total}
                  caption={`Prévia da medição do contrato de serviço ${contract.number}`}
                  serviceTypes={serviceTypes}
                  showMoisture={hasPointLine(contract)}
                  canTickets={canTickets}
                  newTab
                  action={(group) => (
                    <TakeOutButton code={group.scaleCode ?? ""} onClick={() => takeOut(group.ticketId)} />
                  )}
                />
              )}
              {preview.flagged.length > 0 ? <FlagList flags={preview.flagged} /> : null}
              {preview.flagged.length > 0 ? (
                <Button type="button" variant="secondary" className="self-start" onClick={redo}>
                  {STATEMENT_FORM_TEXTS.recalculate}
                </Button>
              ) : null}
            </div>
          ) : null}
        </section>
      ) : null}

      {preview && billable > 0 ? (
        <section aria-labelledby="confirmar" className="flex flex-col gap-4">
          <h2 id="confirmar" className="text-lg font-semibold">{`3. ${STATEMENT_FORM_TEXTS.confirmTitle}`}</h2>
          <fieldset disabled={register.isPending} className="grid grid-cols-1 gap-4 *:min-w-0 md:grid-cols-2">
            <Field data-invalid={fieldErrors.issued_on ? true : undefined}>
              <FieldLabel htmlFor="medicao-data">{STATEMENT_FORM_TEXTS.issuedOn}</FieldLabel>
              <DateInput
                id="medicao-data"
                value={issuedOn}
                max={today}
                aria-invalid={fieldErrors.issued_on ? true : undefined}
                aria-describedby={fieldErrors.issued_on ? "medicao-data-erro" : undefined}
                onChange={setIssuedOn}
              />
              {fieldErrors.issued_on ? <FieldErrorMessage id="medicao-data-erro" message={fieldErrors.issued_on} /> : null}
            </Field>
            <Field data-invalid={fieldErrors.category_id ? true : undefined}>
              <FieldLabel htmlFor="medicao-categoria">{STATEMENT_FORM_TEXTS.category}</FieldLabel>
              <CategorySelect
                id="medicao-categoria"
                kind="income"
                value={chosenCategory}
                aria-invalid={fieldErrors.category_id ? true : undefined}
                aria-describedby={fieldErrors.category_id ? "medicao-categoria-erro" : undefined}
                onChange={(id) => {
                  setCategoryTouched(true);
                  setCategoryId(id);
                }}
              />
              {fieldErrors.category_id ? <FieldErrorMessage id="medicao-categoria-erro" message={fieldErrors.category_id} /> : null}
            </Field>
          </fieldset>
          <p aria-live="polite" className="text-sm">
            {isCalendarDate(issuedOn) ? echoLine(contract, preview.total, issuedOn) : null}
          </p>
        </section>
      ) : null}

      {confirmAlert}

      <Form form={barForm} onSubmit={confirm} warnOnLeave={false}>
        <FormActions
          submitLabel={STATEMENT_FORM_TEXTS.confirm}
          pendingLabel={STATEMENT_FORM_TEXTS.confirming}
          cancelLabel={STATEMENT_FORM_TEXTS.cancel}
          onCancel={() => router.push(serviceContractPath(contract.id))}
          submitDisabled={!canConfirm}
          submitDescribedBy={stale ? "previa-desatualizada" : undefined}
          summary={
            <>
              <p className="text-sm tabular-nums">
                {preview ? `${ticketsText(ticketsInPreview)} · ${formatMoney(preview.total)}` : null}
              </p>
              <p role="status" className="sr-only">
                {politeTotal}
              </p>
            </>
          }
        />
      </Form>
      <ReopenServiceContractDialog
        target={contract}
        open={reopening}
        onOpenChange={setReopening}
        onDone={() => {
          setConfirmError(null);
          redo();
        }}
        onGone={() => void refreshContract(queryClient, contract.id)}
        onRefresh={() => void refreshContract(queryClient, contract.id, { throwOnError: true }).catch(sayReadError)}
      />
    </div>
  );
}

function ClosedNotice({ contract }: { contract: ServiceContract }) {
  const isOwner = useIsOwner();
  const queryClient = useQueryClient();
  const [reopening, setReopening] = useState(false);
  return (
    <Alert variant="info" role="status">
      <Info aria-hidden="true" />
      <AlertDescription className="flex flex-col items-start gap-3">
        <p>{STATEMENT_FORM_TEXTS.closed}</p>
        <div className="flex flex-wrap gap-2">
          <Button asChild variant="outline">
            <Link href={serviceContractPath(contract.id)}>{STATEMENT_FORM_TEXTS.back}</Link>
          </Button>
          {isOwner ? (
            <Button type="button" variant="outline" onClick={() => setReopening(true)}>
              {STATEMENT_FORM_TEXTS.reopen}
            </Button>
          ) : null}
        </div>
      </AlertDescription>
      <ReopenServiceContractDialog
        target={contract}
        open={reopening}
        onOpenChange={setReopening}
        onDone={() => undefined}
        onGone={() => void refreshContract(queryClient, contract.id)}
        onRefresh={() => void refreshContract(queryClient, contract.id, { throwOnError: true }).catch(sayReadError)}
      />
    </Alert>
  );
}

function StatementFormView({ contract }: { contract: ServiceContract }) {
  const canSuggest = useCan("service_contract:update");
  const links = useTicketLinks(contract.id, { page: 1, per_page: 1 }, { enabled: contract.status === "open" });
  const title = `${STATEMENT_FORM_TEXTS.crumb} · ${fullName(contract)}`;
  let body: ReactNode;
  if (contract.status === "closed") body = <ClosedNotice contract={contract} />;
  else if (links.isPending) body = <BlocksSkeleton blocks={2} />;
  else if ((links.data?.meta.total ?? 0) === 0 && !links.error) {
    body = (
      <EmptyState
        icon={Link2}
        title={STATEMENT_FORM_TEXTS.noLinksTitle}
        description={STATEMENT_FORM_TEXTS.noLinksText}
        action={
          canSuggest ? (
            <Button asChild>
              <Link href={suggestionsPath(contract.id)}>{STATEMENT_FORM_TEXTS.suggest}</Link>
            </Button>
          ) : undefined
        }
      />
    );
  } else body = <StatementForm contract={contract} />;
  return (
    <div className="mx-auto flex w-full max-w-6xl flex-col gap-6">
      <DocumentTitle title={title} />
      <PageHeader
        title={title}
        breadcrumb={
          <PageBreadcrumb
            trail={[
              { label: "Contratos de serviço", href: SERVICE_CONTRACTS_PATH },
              { label: contract.number, href: serviceContractPath(contract.id) },
            ]}
            current={STATEMENT_FORM_TEXTS.crumb}
          />
        }
        description={`${productLine(contract)} · ${basisLabel(contract.billing_basis).toLocaleLowerCase("pt-BR")}`}
      />
      {body}
    </div>
  );
}

function Loader({ contractId }: { contractId: string }) {
  const contract = useServiceContract(contractId);
  if (contract.isLoadingError && isForbidden(contract.error)) return <ForbiddenState />;
  if (contract.isLoadingError && isNotFound(contract.error)) return <NotFoundState listName="contratos de serviço" listHref={SERVICE_CONTRACTS_PATH} />;
  if (contract.isPending) {
    return (
      <div className="mx-auto w-full max-w-6xl">
        <TitleSkeleton />
        <BlocksSkeleton blocks={2} />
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
  return <StatementFormView contract={contract.data} />;
}

function Gate({ contractId }: { contractId: string }) {
  const canCreate = useCan("service_statement:create");
  const canRead = useCan("service_contract:read");
  return canCreate && canRead ? <Loader contractId={contractId} /> : <ForbiddenState />;
}

export function StatementFormPage({ contractId }: { contractId: string }) {
  return (
    <GrainMerchantOnly>
      <Gate contractId={contractId} />
    </GrainMerchantOnly>
  );
}
