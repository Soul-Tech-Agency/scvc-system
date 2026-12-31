"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useQueryClient } from "@tanstack/react-query";
import { ReceiptText, TriangleAlert } from "lucide-react";
import { parseAsInteger, parseAsString, useQueryState } from "nuqs";
import { useEffect, useRef, useState, type FormEvent, type ReactNode, type RefObject } from "react";
import { useForm, useWatch } from "react-hook-form";

import { CANCEL_LABEL } from "@/components/shared/confirm-dialog";
import { DataTable, createDataTableColumnHelper } from "@/components/shared/data-table";
import { DateInput } from "@/components/shared/date-input";
import { EmptyState } from "@/components/shared/empty-state";
import { Form } from "@/components/shared/form";
import { FormField } from "@/components/shared/form-field";
import { Money } from "@/components/shared/formatted-values";
import { MoneyInput } from "@/components/shared/money-input";
import { SubmitButton } from "@/components/shared/submit-button";
import { TextLink } from "@/components/shared/text-link";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Collapsible, CollapsibleContent, CollapsibleTrigger } from "@/components/ui/collapsible";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Textarea } from "@/components/ui/textarea";
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip";
import { useCan } from "@/lib/account/active-company-context";
import { isApiError } from "@/lib/api/api-error";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { formatCalendarDate, formatCount, formatDate, formatMoney } from "@/lib/formatters";
import { notify } from "@/lib/notify";
import { todayInBrasilia } from "@/lib/period";
import { useReturnFocus } from "@/lib/use-return-focus";
import { isCalendarDate } from "@/lib/validators";
import { valueOf } from "@/lib/grain-value";

import { OverdueBadge, TitleStatusBadge } from "../../components/finance-badges";
import { RefreshAlert } from "../../components/detail-parts";
import { RowActions, type RowAction } from "../../components/row-actions";
import { useFinanceSettings } from "../../api/settings";
import {
  SHORTFALL_PAGE_SIZE,
  refreshShortfallCharges,
  useApproveShortfallCharge,
  useDismissShortfallCharge,
  useShortfallCharge,
  useShortfallCharges,
} from "../api/shortfall-charges";
import type { ServiceContract, ShortfallCharge, ShortfallReduction } from "../api/types";
import { clientOf, kilos, receivablePath, sacks, ticketPath } from "../lib/names";
import {
  DISMISS_REASON_MAX,
  approveChargeSchema,
  dismissChargeSchema,
  type ApproveChargeInput,
  type ApproveChargeValues,
  type DismissChargeInput,
  type DismissChargeValues,
} from "../schemas/shortfall-charge-schema";
import { ShortfallStatusBadge } from "./service-badges";

export const WAIVER_SECTION_ID = "isencao";
export const CHARGES_SECTION_ID = "cobrancas";

export const WAIVER_TEXTS = {
  title: "Isenção da taxa de secagem e limpeza",
  measured: "Sacas medidas",
  measuredHelp: "Peso final dos tickets vinculados, depois dos descontos.",
  waived: "Sacas retiradas isentas",
  waivedHelp: "Retiradas do cliente que não pagaram a taxa por este contrato. Retirada cancelada ou desfeita devolve as sacas.",
  remaining: "Saldo de isenção",
  until: "Isenção vale até",
  ended: "A isenção terminou: as retiradas de agora pagam a taxa.",
  noTickets: "Vincule os tickets do cliente: sem tickets vinculados, as retiradas pagam a taxa.",
  negative: "negativo",
  seeCharges: "Ver cobranças",
  chargesTitle: "Taxas de retirada a cobrar",
  chargesLine:
    "Quando um ticket sai do contrato ou tem o peso corrigido para baixo depois das retiradas, a taxa das sacas que ficaram sem cobertura espera aqui o financeiro aprovar ou dispensar.",
  pendingFilter: "Pendentes",
  allFilter: "Todas",
  filterLabel: "Situação das cobranças",
  noPending: "Nenhuma cobrança pendente.",
  noCharges: "Nenhuma cobrança.",
  seeAll: "Ver todas",
  noFee: "Sem taxa",
  bySystem: "pelo sistema",
  approve: "Aprovar",
  dismiss: "Dispensar",
  seeReductions: "Ver as reduções",
  approveSubmit: "Aprovar cobrança",
  approving: "Aprovando…",
  feeLabel: "Taxa por saca",
  feeSuffix: "por saca",
  feeFromSettings: "Taxa da configuração quando a cobrança foi criada.",
  feeMissing: "A configuração não tinha taxa quando a cobrança foi criada. Informe a taxa.",
  dueLabel: "Vencimento",
  noTerm: "A configuração não tem prazo: vence hoje. Mude se precisar.",
  zeroValue: "O valor é R$ 0,00: a cobrança é aprovada sem conta a receber.",
  approved: "Cobrança aprovada. Conta a receber criada.",
  approvedZero: "Cobrança aprovada.",
  dismissSubmit: "Dispensar cobrança",
  dismissing: "Dispensando…",
  dismissText: "Nada é cobrado do cliente por essas sacas. A dispensa fica registrada com o motivo e quem dispensou.",
  dismissNever: "Essas sacas não serão cobradas de novo se o saldo cair outra vez.",
  reasonLabel: "Motivo",
  dismissed: "Cobrança dispensada.",
};

function signedSacks(grams: number): string {
  return `${sacks(grams)} (${kilos(grams)})`;
}

export function negativeBalanceText(remaining: number): string {
  return `Saldo de isenção negativo: ${sacks(-remaining)} retiradas sem taxa além do medido.`;
}

export function pendingChargesText(count: number): string {
  return count === 1 ? "1 cobrança pendente espera o financeiro." : `${formatCount(count)} cobranças pendentes esperam o financeiro.`;
}

export function waiverIntro(contract: ServiceContract, until: string): string {
  const end = isCalendarDate(until) ? `, até ${formatCalendarDate(until)}` : "";
  return `As retiradas de ${contract.product_name ?? "produto"} de ${clientOf(contract)} não pagam a taxa de secagem e limpeza até as sacas medidas neste contrato${end}. O que passar paga a taxa.`;
}

function SectionHeading({ id, children }: { id: string; children: ReactNode }) {
  return (
    <h2 id={id} tabIndex={-1} className="text-lg font-semibold focus-visible:outline-none">
      {children}
    </h2>
  );
}

function BalanceRow({ label, help, children }: { label: string; help?: string; children: ReactNode }) {
  return (
    <div className="flex flex-col gap-0.5 sm:grid sm:grid-cols-[14rem_1fr] sm:gap-4">
      <dt className="text-sm text-muted-foreground" title={help}>
        {label}
        {help ? <span className="block text-xs sm:sr-only">{help}</span> : null}
      </dt>
      <dd className="tabular-nums">{children}</dd>
    </div>
  );
}

export function WaiverBalanceSection({ contract }: { contract: ServiceContract }) {
  const canCharges = useCan("withdrawal:read");
  const [today] = useState(() => todayInBrasilia());
  const balance = contract.waiver_balance;
  if (!balance) return null;
  const negative = balance.remaining_quantity < 0;
  const pending = contract.pending_shortfall_charges ?? 0;
  const empty = balance.measured_quantity === 0 && balance.waived_quantity === 0;
  return (
    <section aria-labelledby={WAIVER_SECTION_ID} className="flex flex-col gap-3">
      <SectionHeading id={WAIVER_SECTION_ID}>{WAIVER_TEXTS.title}</SectionHeading>
      <p className="text-sm">{waiverIntro(contract, balance.until)}</p>
      <dl aria-labelledby={WAIVER_SECTION_ID} className="flex flex-col gap-2">
        <BalanceRow label={WAIVER_TEXTS.measured} help={WAIVER_TEXTS.measuredHelp}>
          {signedSacks(balance.measured_quantity)}
        </BalanceRow>
        <BalanceRow label={WAIVER_TEXTS.waived} help={WAIVER_TEXTS.waivedHelp}>
          {signedSacks(balance.waived_quantity)}
        </BalanceRow>
        <BalanceRow label={WAIVER_TEXTS.remaining}>
          {negative ? (
            <span className="inline-flex items-center gap-1 text-warning">
              <TriangleAlert aria-hidden="true" className="size-4" />
              <span className="sr-only">{`${WAIVER_TEXTS.negative} `}</span>
              {signedSacks(balance.remaining_quantity)}
            </span>
          ) : (
            signedSacks(balance.remaining_quantity)
          )}
        </BalanceRow>
        {isCalendarDate(balance.until) ? (
          <BalanceRow label={WAIVER_TEXTS.until}>
            <span className="flex flex-col">
              <span>{formatCalendarDate(balance.until)}</span>
              {balance.until < today ? <span className="text-sm text-muted-foreground">{WAIVER_TEXTS.ended}</span> : null}
            </span>
          </BalanceRow>
        ) : null}
      </dl>
      {empty ? <p className="text-sm text-muted-foreground">{WAIVER_TEXTS.noTickets}</p> : null}
      {negative ? (
        <Alert variant="warning" role="status">
          <TriangleAlert aria-hidden="true" />
          <AlertDescription className="flex flex-col items-start gap-1">
            <p>{negativeBalanceText(balance.remaining_quantity)}</p>
            {pending > 0 ? (
              <p className="flex flex-wrap items-center gap-2">
                <span>{pendingChargesText(pending)}</span>
                {canCharges ? <TextLink href={`#${CHARGES_SECTION_ID}`}>{WAIVER_TEXTS.seeCharges}</TextLink> : null}
              </p>
            ) : null}
          </AlertDescription>
        </Alert>
      ) : null}
    </section>
  );
}

function originText(charge: ShortfallCharge): string {
  return charge.origin === "ticket_corrected" ? "Peso do ticket corrigido" : "Ticket desvinculado";
}

function byText(name: string | null): string {
  return name ? `por ${name}` : WAIVER_TEXTS.bySystem;
}

export function reductionLine(reduction: ShortfallReduction): string {
  const cause = reduction.ticket_scale_code ? `${reduction.cause_text} (ticket ${reduction.ticket_scale_code})` : reduction.cause_text;
  return `${formatDate(reduction.created_at)} · de ${sacks(reduction.quantity_before)} para ${sacks(reduction.quantity_after)} · ${cause} · ${byText(reduction.created_by_name)}`;
}

function Reductions({ charge }: { charge: ShortfallCharge }) {
  const [open, setOpen] = useState(false);
  const detail = useShortfallCharge(charge.id, { enabled: open });
  const reductions = detail.data?.reductions ?? [];
  return (
    <Collapsible open={open} onOpenChange={setOpen} className="flex flex-col items-start gap-1">
      <CollapsibleTrigger asChild>
        <Button type="button" variant="link" className="h-auto p-0">
          {WAIVER_TEXTS.seeReductions}
        </Button>
      </CollapsibleTrigger>
      <CollapsibleContent>
        {detail.isPending ? (
          <p className="text-sm text-muted-foreground">Carregando…</p>
        ) : detail.isError ? (
          <p className="text-sm text-destructive">Não foi possível carregar as reduções.</p>
        ) : (
          <ul className="flex flex-col gap-0.5 text-sm text-muted-foreground">
            {reductions.map((reduction, index) => (
              <li key={`${reduction.created_at}-${index}`}>{reductionLine(reduction)}</li>
            ))}
          </ul>
        )}
      </CollapsibleContent>
    </Collapsible>
  );
}

function SacksCell({ charge }: { charge: ShortfallCharge }) {
  return (
    <span className="flex flex-col items-end gap-0.5 max-md:items-start">
      <span className="tabular-nums" title={kilos(charge.quantity)}>
        {sacks(charge.quantity)}
      </span>
      {charge.reduced ? (
        <>
          <span className="text-sm text-muted-foreground">{`Reduzida de ${sacks(charge.original_quantity)}`}</span>
          <Reductions charge={charge} />
        </>
      ) : null}
    </span>
  );
}

function ReasonCell({ charge }: { charge: ShortfallCharge }) {
  const canTickets = useCan("ticket:read");
  const code = charge.ticket_scale_code;
  return (
    <span>
      {originText(charge)}
      {code ? (
        <>
          {" · "}
          {canTickets ? <TextLink href={ticketPath(charge.ticket_id)}>{`ticket ${code}`}</TextLink> : `ticket ${code}`}
        </>
      ) : null}
    </span>
  );
}

function SituationCell({ charge }: { charge: ShortfallCharge }) {
  const canTitles = useCan("title:read");
  return (
    <span className="flex flex-col items-start gap-1">
      <ShortfallStatusBadge status={charge.status} />
      {charge.status === "approved" ? (
        <>
          {charge.due_on ? <span className="text-sm">{`vence ${formatCalendarDate(charge.due_on)}`}</span> : null}
          {charge.title_id && charge.title_status ? (
            <span className="flex flex-wrap gap-1">
              {canTitles ? (
                <TextLink href={receivablePath(charge.title_id)}>
                  <TitleStatusBadge status={charge.title_status} kind="receivable" offsetOnly={charge.title_offset_only} offsetAmount={charge.title_encontro_amount} />
                </TextLink>
              ) : (
                <TitleStatusBadge status={charge.title_status} kind="receivable" offsetOnly={charge.title_offset_only} offsetAmount={charge.title_encontro_amount} />
              )}
              {charge.title_overdue ? <OverdueBadge /> : null}
            </span>
          ) : null}
        </>
      ) : null}
      {charge.status === "dismissed" || charge.status === "canceled" ? (
        <span className="flex max-w-64 flex-col text-sm text-muted-foreground">
          {charge.reason ? (
            <Tooltip>
              <TooltipTrigger asChild>
                <span
                  tabIndex={0}
                  className="line-clamp-2 rounded-sm wrap-anywhere focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
                >
                  {charge.reason}
                </span>
              </TooltipTrigger>
              <TooltipContent className="max-w-xs wrap-anywhere">{charge.reason}</TooltipContent>
            </Tooltip>
          ) : null}
          <span>{`${byText(charge.decided_by_name)}${charge.decided_at ? ` · ${formatDate(charge.decided_at)}` : ""}`}</span>
        </span>
      ) : null}
    </span>
  );
}

function CreatedCell({ charge }: { charge: ShortfallCharge }) {
  return (
    <span className="flex flex-col">
      <span className="tabular-nums">{formatDate(charge.created_at)}</span>
      <span className="text-sm text-muted-foreground">{byText(charge.created_by_name)}</span>
    </span>
  );
}

type Deciding = { charge: ShortfallCharge; action: "approve" | "dismiss" } | null;

function focusCharges() {
  document.getElementById(CHARGES_SECTION_ID)?.focus();
}

export function ShortfallChargesSection({ contract }: { contract: ServiceContract }) {
  const canRead = useCan("withdrawal:read");
  return canRead ? <ChargesList contract={contract} /> : null;
}

function ChargesList({ contract }: { contract: ServiceContract }) {
  const canDecide = useCan("withdrawal:update");
  const [filter, setFilter] = useQueryState("cobrancas", parseAsString);
  const [page, setPage] = useQueryState("cobrancas_pagina", parseAsInteger.withDefault(1));
  const all = filter === "todas";
  const charges = useShortfallCharges({
    service_contract_id: contract.id,
    ...(all ? {} : { status: "pending" }),
    page,
    per_page: SHORTFALL_PAGE_SIZE,
  });
  const any = useShortfallCharges({ service_contract_id: contract.id, page: 1, per_page: 1 });
  const [deciding, setDeciding] = useState<Deciding>(null);
  const everHad = (any.data?.meta.total ?? 0) > 0 || (contract.pending_shortfall_charges ?? 0) > 0;
  if (any.isSuccess && !everHad) return null;
  if (any.isPending && (contract.pending_shortfall_charges ?? 0) === 0) return null;

  const dateText = (charge: ShortfallCharge) => formatDate(charge.created_at);
  const actionsOf = (charge: ShortfallCharge): RowAction[] =>
    [{ kind: "destructive", label: WAIVER_TEXTS.dismiss, onSelect: () => setDeciding({ charge, action: "dismiss" }) }];
  const decisions = (charge: ShortfallCharge, phone = false) =>
    canDecide && charge.status === "pending" ? (
      <span className="flex items-center gap-1">
        <Button
          type="button"
          variant="outline"
          size="sm"
          className={phone ? "h-11 flex-1" : undefined}
          onClick={() => setDeciding({ charge, action: "approve" })}
        >
          {WAIVER_TEXTS.approve}
        </Button>
        <RowActions label={`Ações da cobrança de ${dateText(charge)}`} actions={actionsOf(charge)} />
      </span>
    ) : null;

  const helper = createDataTableColumnHelper<ShortfallCharge>();
  const columns = helper.columns([
    helper.display({ id: "created", header: "Criada em", cell: (info) => <CreatedCell charge={info.row.original} /> }),
    helper.display({
      id: "reason",
      header: "Motivo",
      meta: { className: "whitespace-normal" },
      cell: (info) => <ReasonCell charge={info.row.original} />,
    }),
    helper.display({ id: "sacks", header: "Sacas", meta: { align: "right" }, cell: (info) => <SacksCell charge={info.row.original} /> }),
    helper.display({
      id: "fee",
      header: "Taxa",
      meta: { align: "right" },
      cell: (info) =>
        info.row.original.fee_per_sack === null ? (
          <span className="text-muted-foreground">{WAIVER_TEXTS.noFee}</span>
        ) : (
          <Money value={info.row.original.fee_per_sack} per="sc" />
        ),
    }),
    helper.display({
      id: "value",
      header: "Valor",
      meta: { align: "right" },
      cell: (info) => (info.row.original.value === null ? <span>—</span> : <Money value={info.row.original.value} />),
    }),
    helper.display({
      id: "status",
      header: "Situação",
      meta: { className: "whitespace-normal" },
      cell: (info) => <SituationCell charge={info.row.original} />,
    }),
    helper.display({
      id: "actions",
      header: "Ações",
      meta: { align: "right", hiddenHeader: true },
      cell: (info) => decisions(info.row.original),
    }),
  ]);

  return (
    <section aria-labelledby={CHARGES_SECTION_ID} className="flex flex-col gap-3">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <SectionHeading id={CHARGES_SECTION_ID}>{WAIVER_TEXTS.chargesTitle}</SectionHeading>
        <Select
          value={all ? "todas" : "pendentes"}
          onValueChange={(next) => {
            void setFilter(next === "todas" ? "todas" : null);
            void setPage(null);
          }}
        >
          <SelectTrigger aria-label={WAIVER_TEXTS.filterLabel} className="w-40 max-sm:h-11">
            <SelectValue />
          </SelectTrigger>
          <SelectContent>
            <SelectItem value="pendentes">{WAIVER_TEXTS.pendingFilter}</SelectItem>
            <SelectItem value="todas">{WAIVER_TEXTS.allFilter}</SelectItem>
          </SelectContent>
        </Select>
      </div>
      <p className="text-sm text-muted-foreground">{WAIVER_TEXTS.chargesLine}</p>
      <DataTable<ShortfallCharge>
        caption={`Taxas de retirada a cobrar do contrato ${contract.number}`}
        columns={columns}
        data={charges.data?.data}
        total={charges.data?.meta.total}
        getRowId={(charge) => charge.id}
        isPending={charges.isPending}
        isFetching={charges.isFetching}
        error={charges.error}
        onRetry={() => void charges.refetch()}
        empty={
          <EmptyState
            icon={ReceiptText}
            description={null}
            title={all ? WAIVER_TEXTS.noCharges : WAIVER_TEXTS.noPending}
            action={
              !all && everHad ? (
                <Button type="button" variant="outline" onClick={() => void setFilter("todas")}>
                  {WAIVER_TEXTS.seeAll}
                </Button>
              ) : undefined
            }
            headingLevel={3}
          />
        }
        pagination={{
          page,
          perPage: SHORTFALL_PAGE_SIZE,
          onPageChange: (next) => void setPage(next),
          onPerPageChange: () => undefined,
          pageSizes: [SHORTFALL_PAGE_SIZE],
        }}
        mobileRow={(charge) => (
          <div className="flex flex-col gap-2">
            <div className="flex items-start justify-between gap-2">
              <CreatedCell charge={charge} />
              <SituationCell charge={charge} />
            </div>
            <ReasonCell charge={charge} />
            <span className="flex flex-wrap items-start gap-3 text-sm">
              <SacksCell charge={charge} />
              {charge.fee_per_sack === null ? (
                <span className="text-muted-foreground">{WAIVER_TEXTS.noFee}</span>
              ) : (
                <Money value={charge.fee_per_sack} per="sc" />
              )}
              {charge.value === null ? <span>—</span> : <Money value={charge.value} />}
            </span>
            {decisions(charge, true)}
          </div>
        )}
      />
      <ApproveChargeDialog
        contract={contract}
        charge={deciding?.action === "approve" ? deciding.charge : null}
        onOpenChange={(next) => {
          if (!next) setDeciding(null);
        }}
      />
      <DismissChargeDialog
        contract={contract}
        charge={deciding?.action === "dismiss" ? deciding.charge : null}
        onOpenChange={(next) => {
          if (!next) setDeciding(null);
        }}
      />
    </section>
  );
}

function stopOuterSubmit(event: FormEvent) {
  event.stopPropagation();
}

export function chargeDescription(contract: ServiceContract): string {
  return `${clientOf(contract)} · ${contract.product_name ?? "produto"} · contrato ${contract.number}`;
}

type Blocking = { message: string } | null;

function blockingOf(error: unknown): Blocking {
  if (isApiError(error) && (error.code === "shortfall_charge_decided" || error.code === "conflict")) {
    return {
      message:
        error.code === "conflict"
          ? "Esta cobrança mudou desde que você abriu. Atualize e tente de novo."
          : "Esta cobrança já foi decidida.",
    };
  }
  return null;
}

const APPROVE_ERRORS: ApiErrorOptions<ApproveChargeInput> = {
  codes: { shortfall_charge_decided: "none", conflict: "none", not_found: "none" },
  fields: { fee_per_sack: "fee", due_on: "due" },
};

const DISMISS_ERRORS: ApiErrorOptions<DismissChargeInput> = {
  codes: { shortfall_charge_decided: "none", conflict: "none", not_found: "none" },
  fields: { reason: "reason" },
};

function useDecisionDialog(contract: ServiceContract, onOpenChange: (open: boolean) => void) {
  const queryClient = useQueryClient();
  const [blocking, setBlocking] = useState<Blocking>(null);
  const refresh = () => {
    setBlocking(null);
    void refreshShortfallCharges(queryClient, contract.id);
    onOpenChange(false);
  };
  const handle = async (error: unknown) => {
    if (isApiError(error) && error.status === 404) {
      onOpenChange(false);
      await refreshShortfallCharges(queryClient, contract.id);
      return;
    }
    setBlocking(blockingOf(error));
    throw error;
  };
  return { blocking, refresh, handle };
}

function proposedDue(charge: ShortfallCharge, today: string): string {
  return charge.proposed_due_on && charge.proposed_due_on >= today ? charge.proposed_due_on : today;
}

function ApproveForm({
  contract,
  charge,
  onClose,
  onDecided,
}: {
  contract: ServiceContract;
  charge: ShortfallCharge;
  onClose: () => void;
  onDecided: () => void;
}) {
  const [today] = useState(() => todayInBrasilia());
  const settings = useFinanceSettings();
  const term = settings.data?.shortfall_charge_term_business_days;
  const approve = useApproveShortfallCharge(charge);
  const { blocking, refresh, handle } = useDecisionDialog(contract, (open) => {
    if (!open) onClose();
  });
  const form = useForm<ApproveChargeInput, unknown, ApproveChargeValues>({
    resolver: zodResolver(approveChargeSchema({ currentFee: charge.fee_per_sack, today })),
    mode: "onTouched",
    defaultValues: { fee: charge.fee_per_sack, due: proposedDue(charge, today) },
  });
  const fee = useWatch({ control: form.control, name: "fee" });
  const due = useWatch({ control: form.control, name: "due" });
  const value = typeof fee === "number" && fee > 0 ? valueOf(charge.quantity, fee) : null;

  useEffect(() => {
    form.setFocus(charge.fee_per_sack === null ? "fee" : "due");
  }, [form, charge.fee_per_sack]);

  const onSubmit = async (values: ApproveChargeValues) => {
    try {
      await approve.mutateAsync({ version: charge.version, ...values });
    } catch (error) {
      await handle(error);
      return;
    }
    notify.success(value === 0 ? WAIVER_TEXTS.approvedZero : WAIVER_TEXTS.approved);
    onClose();
    onDecided();
  };

  const dueHelp =
    term === null
      ? WAIVER_TEXTS.noTerm
      : term !== undefined
        ? `Hoje mais ${formatCount(term)} ${term === 1 ? "dia útil" : "dias úteis"}, o prazo da configuração.`
        : undefined;

  return (
    <Form form={form} onSubmit={onSubmit} apiErrors={APPROVE_ERRORS} warnOnLeave={false} className="gap-4">
      {blocking ? <RefreshAlert message={blocking.message} onRefresh={refresh} /> : null}
      <FormField
        control={form.control}
        name="fee"
        label={WAIVER_TEXTS.feeLabel}
        description={charge.fee_per_sack === null ? WAIVER_TEXTS.feeMissing : WAIVER_TEXTS.feeFromSettings}
        render={({ field, controlProps }) => (
          <MoneyInput
            {...controlProps}
            ref={field.ref}
            name={field.name}
            value={field.value}
            onChange={field.onChange}
            onBlur={field.onBlur}
            suffix={WAIVER_TEXTS.feeSuffix}
            className="sm:max-w-60"
          />
        )}
      />
      <FormField
        control={form.control}
        name="due"
        label={WAIVER_TEXTS.dueLabel}
        description={dueHelp}
        render={({ field, controlProps }) => (
          <DateInput
            {...controlProps}
            ref={field.ref}
            name={field.name}
            value={field.value}
            min={today}
            onChange={field.onChange}
            onBlur={field.onBlur}
            className="sm:max-w-60"
          />
        )}
      />
      {value !== null && (value === 0 || isCalendarDate(due)) ? (
        <p className="text-sm tabular-nums">
          {value === 0
            ? WAIVER_TEXTS.zeroValue
            : `Será criada uma conta a receber de ${clientOf(contract)} de ${formatMoney(value)}, vencendo em ${formatCalendarDate(due)}.`}
        </p>
      ) : null}
      <DialogFooter>
        <Button type="button" variant="outline" onClick={onClose}>
          {CANCEL_LABEL}
        </Button>
        <SubmitButton pendingLabel={WAIVER_TEXTS.approving}>
          {WAIVER_TEXTS.approveSubmit}
        </SubmitButton>
      </DialogFooter>
    </Form>
  );
}

function DismissForm({
  contract,
  charge,
  onClose,
  onDecided,
}: {
  contract: ServiceContract;
  charge: ShortfallCharge;
  onClose: () => void;
  onDecided: () => void;
}) {
  const dismiss = useDismissShortfallCharge(charge);
  const { blocking, refresh, handle } = useDecisionDialog(contract, (open) => {
    if (!open) onClose();
  });
  const form = useForm<DismissChargeInput, unknown, DismissChargeValues>({
    resolver: zodResolver(dismissChargeSchema),
    mode: "onTouched",
    defaultValues: { reason: "" },
  });
  const reason = useWatch({ control: form.control, name: "reason" });

  useEffect(() => {
    form.setFocus("reason");
  }, [form]);

  const onSubmit = async (values: DismissChargeValues) => {
    try {
      await dismiss.mutateAsync({ version: charge.version, reason: values.reason });
    } catch (error) {
      await handle(error);
      return;
    }
    notify.success(WAIVER_TEXTS.dismissed);
    onClose();
    onDecided();
  };

  return (
    <Form form={form} onSubmit={onSubmit} apiErrors={DISMISS_ERRORS} warnOnLeave={false} className="gap-4">
      {blocking ? <RefreshAlert message={blocking.message} onRefresh={refresh} /> : null}
      <FormField
        control={form.control}
        name="reason"
        label={WAIVER_TEXTS.reasonLabel}
        description={`${[...reason.trim()].length}/${DISMISS_REASON_MAX}`}
        render={({ field, controlProps }) => (
          <Textarea
            {...controlProps}
            ref={field.ref}
            name={field.name}
            value={field.value}
            rows={3}
            onChange={field.onChange}
            onBlur={field.onBlur}
          />
        )}
      />
      <DialogFooter>
        <Button type="button" variant="outline" onClick={onClose}>
          {CANCEL_LABEL}
        </Button>
        <SubmitButton pendingLabel={WAIVER_TEXTS.dismissing} variant="destructive">
          {WAIVER_TEXTS.dismissSubmit}
        </SubmitButton>
      </DialogFooter>
    </Form>
  );
}

function DecisionDialog({
  charge,
  title,
  description,
  onOpenChange,
  decidedRef,
  children,
}: {
  charge: ShortfallCharge | null;
  title: string;
  description: ReactNode;
  onOpenChange: (open: boolean) => void;
  decidedRef: RefObject<boolean>;
  children: ReactNode;
}) {
  const returnFocus = useReturnFocus((event) => {
    if (!decidedRef.current) return;
    decidedRef.current = false;
    event.preventDefault();
    focusCharges();
  });
  return (
    <Dialog open={charge !== null} onOpenChange={onOpenChange}>
      <DialogContent
        className="sm:max-w-md"
        onOpenAutoFocus={returnFocus.onOpenAutoFocus}
        onCloseAutoFocus={returnFocus.onCloseAutoFocus}
        onSubmit={stopOuterSubmit}
      >
        {charge ? (
          <>
            <DialogHeader>
              <DialogTitle className="wrap-anywhere">{title}</DialogTitle>
              <DialogDescription asChild>
                <div className="flex flex-col gap-2 wrap-anywhere">{description}</div>
              </DialogDescription>
            </DialogHeader>
            {children}
          </>
        ) : null}
      </DialogContent>
    </Dialog>
  );
}

export function ApproveChargeDialog({
  contract,
  charge,
  onOpenChange,
}: {
  contract: ServiceContract;
  charge: ShortfallCharge | null;
  onOpenChange: (open: boolean) => void;
}) {
  const decidedRef = useRef(false);
  return (
    <DecisionDialog
      charge={charge}
      title={charge ? `Aprovar a cobrança de ${sacks(charge.quantity)}` : ""}
      description={
        <>
          <p>{chargeDescription(contract)}</p>
          {charge?.reduced ? <p>{`Reduzida de ${sacks(charge.original_quantity)}.`}</p> : null}
        </>
      }
      onOpenChange={onOpenChange}
      decidedRef={decidedRef}
    >
      {charge ? (
        <ApproveForm
          key={charge.id}
          contract={contract}
          charge={charge}
          onClose={() => onOpenChange(false)}
          onDecided={() => {
            decidedRef.current = true;
          }}
        />
      ) : null}
    </DecisionDialog>
  );
}

export function DismissChargeDialog({
  contract,
  charge,
  onOpenChange,
}: {
  contract: ServiceContract;
  charge: ShortfallCharge | null;
  onOpenChange: (open: boolean) => void;
}) {
  const decidedRef = useRef(false);
  return (
    <DecisionDialog
      charge={charge}
      title={charge ? `Dispensar a cobrança de ${sacks(charge.quantity)}?` : ""}
      description={
        <>
          <p>{chargeDescription(contract)}</p>
          <p>{WAIVER_TEXTS.dismissText}</p>
          <p>{WAIVER_TEXTS.dismissNever}</p>
        </>
      }
      onOpenChange={onOpenChange}
      decidedRef={decidedRef}
    >
      {charge ? (
        <DismissForm
          key={charge.id}
          contract={contract}
          charge={charge}
          onClose={() => onOpenChange(false)}
          onDecided={() => {
            decidedRef.current = true;
          }}
        />
      ) : null}
    </DecisionDialog>
  );
}
