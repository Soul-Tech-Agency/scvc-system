"use client";

import { WalletCards } from "lucide-react";
import { parseAsString, parseAsStringLiteral } from "nuqs";
import { useRef, useState, type ReactNode } from "react";

import { DataTable, createDataTableColumnHelper } from "@/components/shared/data-table";
import { EmptyState } from "@/components/shared/empty-state";
import { FilterBar } from "@/components/shared/filter-bar";
import { FilterSelect } from "@/components/shared/filter-select";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { DateTime, Money } from "@/components/shared/formatted-values";
import { MonthRangeFilter } from "@/components/shared/month-range-filter";
import { PageHeader } from "@/components/shared/page-header";
import { PartnerCombobox } from "@/components/shared/partner-combobox";
import { Button } from "@/components/ui/button";
import { useCan } from "@/lib/account/active-company-context";
import { focusPageHeading } from "@/lib/focus-page-heading";
import { formatMoney } from "@/lib/formatters";
import { useListFilters, usePaginationParams } from "@/lib/list-params";
import { currentMonthInBrasilia, formatYearMonth } from "@/lib/month";
import { useMonthPeriodParams, type MonthPeriodValue } from "@/lib/month-period";
import { todayInBrasilia } from "@/lib/period";
import { useMediaQuery } from "@/lib/use-media-query";
import { cn } from "@/lib/utils";

import { useEmployeePayments, type EmployeePayment } from "../api/employee-payments";
import type { EmployeePaymentListParams } from "../api/keys";
import {
  EMPLOYEE_PAYMENT_KINDS,
  EMPLOYEE_PAYMENT_KIND_LABELS,
  REMOVED_EMPLOYEE_LABEL,
  employeePaymentCountText,
  employeePaymentKindLabel,
  halfDaysOf,
  paymentKindLine,
  perDayAmount,
  type EmployeePaymentKind,
} from "../lib/employee-payments";
import { isForbidden } from "../lib/page-errors";
import { OPERATION_PATHS, employeePaymentPath, titleHref } from "../lib/paths";
import { usePoliteText } from "../lib/use-polite-text";
import { CancelEmployeePaymentDialog } from "./cancel-employee-payment-dialog";
import { EmployeePaymentsNav } from "./employee-payments-nav";
import { EmployeePaymentStatusBadge, TitleBadges } from "./finance-badges";
import { CreateLink, FilteredEmpty, ListCount } from "./list-parts";
import { RowActions, type RowAction } from "./row-actions";
import { TextLink } from "@/components/shared/text-link";

export const DEFAULT_PAYMENT_MONTHS = "3m";

export const EMPLOYEE_PAYMENTS_TEXTS = {
  title: "Pagamentos a funcionários",
  description: "O que a companhia pagou a cada funcionário, por tipo e mês. Cada pagamento gera uma conta a pagar.",
  create: "Registrar pagamento",
  caption: "Lista de pagamentos a funcionários",
  emptyTitle: "Nenhum pagamento neste período",
  emptyText:
    "Registre aqui o salário, as diárias, o vale, as horas extras e o que mais a companhia paga a cada funcionário. Cada pagamento gera uma conta a pagar.",
  filteredText:
    "Nenhum pagamento corresponde aos filtros escolhidos. Confira o que você escolheu ou limpe os filtros.",
  changePeriod: "Mudar o período",
};

const STATUS_VALUES = ["canceled", "todas"] as const;
type StatusFilter = (typeof STATUS_VALUES)[number];

const STATUS_OPTIONS = [
  { value: "registered", label: "Registrados" },
  { value: "canceled", label: "Cancelados" },
] as const;

const KIND_OPTIONS = EMPLOYEE_PAYMENT_KINDS.map((kind) => ({ value: kind, label: EMPLOYEE_PAYMENT_KIND_LABELS[kind] }));

const paymentFilters = {
  funcionario: parseAsString,
  tipo: parseAsStringLiteral(EMPLOYEE_PAYMENT_KINDS),
  situacao: parseAsStringLiteral(STATUS_VALUES),
};

type FilterValues = {
  months: MonthPeriodValue;
  funcionario: string | null;
  tipo: EmployeePaymentKind | null;
  situacao: StatusFilter | null;
};

export function totalLineText(amount: number, count: number | null): string {
  const tail =
    count === null
      ? "nos pagamentos registrados"
      : count === 1
        ? "no único pagamento registrado"
        : `nos ${count} pagamentos registrados`;
  return `Total no filtro: ${formatMoney(amount)} (${tail})`;
}

export function isPaymentOverdue(payment: EmployeePayment, today: string): boolean {
  if (payment.status !== "registered" || payment.title_status === "settled") return false;
  if (payment.title_overdue !== null) return payment.title_overdue;
  return (payment.open_amount ?? 0) > 0 && payment.due_on < today;
}

export function paymentDueOn(payment: EmployeePayment): string {
  return payment.title_next_due_on ?? payment.due_on;
}

function employeeName(payment: EmployeePayment): string {
  return payment.employee_name ?? REMOVED_EMPLOYEE_LABEL;
}

export function employeeLink(employeeId: string): string {
  return `/funcionarios?parceiro=${employeeId}&situacao=all`;
}

function openPeriod(container: HTMLElement | null): void {
  const button = container?.querySelector("button");
  button?.focus();
  button?.click();
}

export function PaymentSituation({ payment, today }: { payment: EmployeePayment; today: string }) {
  if (payment.status === "canceled") return <EmployeePaymentStatusBadge status="canceled" />;
  if (!payment.title_status) return null;
  return (
    <span className="flex flex-col gap-1">
      <TitleBadges status={payment.title_status} overdue={isPaymentOverdue(payment, today)} kind="payable" />
      {payment.title_status !== "settled" ? (
        <span className="text-sm text-muted-foreground">
          {"vence em "}
          <DateTime value={paymentDueOn(payment)} format="date" />
        </span>
      ) : null}
    </span>
  );
}

function PaymentValue({ payment }: { payment: EmployeePayment }) {
  const perDay =
    payment.kind === "daily_wage" && payment.days !== null
      ? perDayAmount(payment.amount, halfDaysOf(payment.days))
      : null;
  return (
    <span className="flex flex-col items-end">
      <Money value={payment.amount} />
      {perDay !== null ? (
        <span className="text-sm text-muted-foreground">
          <Money value={perDay} per="dia" />
        </span>
      ) : null}
    </span>
  );
}

export function useEmployeePaymentActions() {
  const canSeeTitles = useCan("title:read");
  const canSeeEmployees = useCan("employee:read");
  const canCancel = useCan("employee_payment:delete");
  return (payment: EmployeePayment, cancel: () => void): RowAction[] => {
    const registered = payment.status === "registered";
    return [
      { kind: "link", label: "Ver pagamento", href: employeePaymentPath(payment.id) },
      ...(canSeeTitles && registered && payment.title_id
        ? [{ kind: "link" as const, label: "Ver conta a pagar", href: titleHref(payment.title_id, "payable") }]
        : []),
      ...(canSeeEmployees
        ? [{ kind: "link" as const, label: "Ver funcionário", href: employeeLink(payment.employee_id) }]
        : []),
      ...(canCancel && registered
        ? [{ kind: "destructive" as const, label: "Cancelar pagamento", onSelect: cancel }]
        : []),
    ];
  };
}

function EmployeePaymentsList() {
  const canCreate = useCan("employee_payment:create");
  const canReadPartners = useCan("partner:read");
  const isDesktop = useMediaQuery("(min-width: 768px)", true);
  const periodRef = useRef<HTMLDivElement>(null);
  const pagination = usePaginationParams();
  const { filters, setFilters, clearFilters, activeKeys } = useListFilters(paymentFilters);
  const months = useMonthPeriodParams({ defaultPreset: DEFAULT_PAYMENT_MONTHS, allowAll: true });
  const [currentMonth] = useState(() => currentMonthInBrasilia());
  const [today] = useState(() => todayInBrasilia());
  const status = filters.situacao === "todas" ? null : (filters.situacao ?? "registered");
  const params: EmployeePaymentListParams = {
    ...pagination.apiParams,
    ...months.apiParams(currentMonth),
    ...(filters.funcionario ? { employee_id: filters.funcionario } : {}),
    ...(filters.tipo ? { kind: filters.tipo } : {}),
    ...(status ? { status } : {}),
  };
  const payments = useEmployeePayments(params);
  const actionsFor = useEmployeePaymentActions();
  const [canceling, setCanceling] = useState<EmployeePayment | null>(null);
  const [confirming, setConfirming] = useState(false);
  const [canceled, setCanceled] = useState(false);
  const total = payments.data?.meta.total;
  const totals = payments.data?.meta.totals;
  const polite = usePoliteText(
    payments.data && !payments.isPlaceholderData && totals
      ? `${employeePaymentCountText(total ?? 0)}, total ${formatMoney(totals.amount)}`
      : "",
  );

  if (isForbidden(payments.error)) return <ForbiddenState />;

  const monthsChanged = months.value.preset !== DEFAULT_PAYMENT_MONTHS;
  const isFiltered = activeKeys.length > 0 || monthsChanged;

  const clearAll = () => {
    clearFilters();
    months.setValue({ preset: DEFAULT_PAYMENT_MONTHS, from: null, to: null });
  };

  const menuLabel = (payment: EmployeePayment) =>
    `Ações do pagamento de ${employeePaymentKindLabel(payment.kind)} de ${employeeName(payment)}`;
  const actions = (payment: EmployeePayment) =>
    actionsFor(payment, () => {
      setCanceled(false);
      setCanceling(payment);
      setConfirming(true);
    });
  const createLink = canCreate ? (
    <CreateLink href={OPERATION_PATHS.newEmployeePayment}>{EMPLOYEE_PAYMENTS_TEXTS.create}</CreateLink>
  ) : null;

  const muted = (payment: EmployeePayment) => (payment.status === "canceled" ? "text-muted-foreground" : undefined);

  const helper = createDataTableColumnHelper<EmployeePayment>();
  const columns = helper.columns([
    helper.display({
      id: "payment",
      header: "Pagamento",
      meta: { className: "whitespace-normal wrap-anywhere" },
      cell: (info) => (
        <span className={cn("flex flex-col", muted(info.row.original))}>
          <TextLink href={employeePaymentPath(info.row.original.id)} className="wrap-anywhere">
            {employeeName(info.row.original)}
          </TextLink>
          <span className="text-sm text-muted-foreground">
            {paymentKindLine(info.row.original.kind, info.row.original.days)}
          </span>
          <span className="text-sm text-muted-foreground tabular-nums lg:hidden">
            {formatYearMonth(info.row.original.reference_month)}
          </span>
        </span>
      ),
    }),
    helper.display({
      id: "month",
      header: "Mês",
      meta: { className: "max-lg:hidden" },
      cell: (info) => (
        <span className={cn("tabular-nums", muted(info.row.original))}>
          {formatYearMonth(info.row.original.reference_month)}
        </span>
      ),
    }),
    helper.display({
      id: "amount",
      header: "Valor",
      meta: { align: "right" },
      cell: (info) => (
        <span className={muted(info.row.original)}>
          <PaymentValue payment={info.row.original} />
        </span>
      ),
    }),
    helper.display({
      id: "situation",
      header: "Situação",
      cell: (info) => <PaymentSituation payment={info.row.original} today={today} />,
    }),
    helper.display({
      id: "actions",
      header: "Ações",
      meta: { align: "right", hiddenHeader: true },
      cell: (info) => <RowActions label={menuLabel(info.row.original)} actions={actions(info.row.original)} />,
    }),
  ]);

  const empty = isFiltered ? (
    <FilteredEmpty description={EMPLOYEE_PAYMENTS_TEXTS.filteredText} onClear={clearAll} />
  ) : (
    <EmptyState
      icon={WalletCards}
      title={EMPLOYEE_PAYMENTS_TEXTS.emptyTitle}
      description={EMPLOYEE_PAYMENTS_TEXTS.emptyText}
      action={
        <div className="flex flex-wrap justify-center gap-2">
          <Button type="button" variant="outline" onClick={() => openPeriod(periodRef.current)}>
            {EMPLOYEE_PAYMENTS_TEXTS.changePeriod}
          </Button>
          {createLink}
        </div>
      }
    />
  );

  const values: FilterValues = {
    months: months.value,
    funcionario: filters.funcionario,
    tipo: filters.tipo,
    situacao: filters.situacao,
  };

  const apply = ({ months: nextMonths, ...rest }: FilterValues) => {
    setFilters(rest);
    if (nextMonths !== months.value) months.setValue(nextMonths);
  };

  const monthsControl = (value: MonthPeriodValue, change: (next: MonthPeriodValue) => void) => (
    <div ref={periodRef} className="max-md:w-full">
      <MonthRangeFilter value={value} allowAll onChange={change} />
    </div>
  );
  const employeeControl = (value: string | null, change: (next: string | null) => void) =>
    canReadPartners ? (
      <PartnerCombobox
        variant="filter"
        type="employee"
        label="Funcionário"
        allLabel="Todos"
        allOptionLabel="Todos os funcionários"
        value={value}
        onChange={(next) => change(next)}
      />
    ) : (
      <p className="text-sm text-muted-foreground">Você não tem permissão para ver os parceiros.</p>
    );
  const kindControl = (value: EmployeePaymentKind | null, change: (next: EmployeePaymentKind | null) => void) => (
    <FilterSelect
      label="Tipo"
      allLabel="Todos"
      allOptionLabel="Todos os tipos"
      options={KIND_OPTIONS}
      value={value}
      onChange={(next) => change(EMPLOYEE_PAYMENT_KINDS.find((kind) => kind === next) ?? null)}
    />
  );
  const statusControl = (value: StatusFilter | null, change: (next: StatusFilter | null) => void) => (
    <FilterSelect
      label="Situação"
      allLabel="Todos"
      options={STATUS_OPTIONS}
      value={value === "todas" ? null : (value ?? "registered")}
      onChange={(next) => change(next === null ? "todas" : next === "canceled" ? "canceled" : null)}
    />
  );

  let filterArea: ReactNode;
  if (isDesktop) {
    filterArea = (
      <FilterBar<FilterValues>
        values={values}
        onChange={apply}
        renderFilters={(draft, change) => (
          <>
            {monthsControl(draft.months, (next) => change({ months: next }))}
            {employeeControl(draft.funcionario, (funcionario) => change({ funcionario }))}
            {kindControl(draft.tipo, (tipo) => change({ tipo }))}
            {statusControl(draft.situacao, (situacao) => change({ situacao }))}
          </>
        )}
        filterCount={4}
        activeCount={activeKeys.length + (monthsChanged ? 1 : 0)}
        isFiltered={isFiltered}
        onClear={clearAll}
      />
    );
  } else {
    filterArea = (
      <div className="flex flex-col gap-3">
        {monthsControl(months.value, (next) => months.setValue(next))}
        {statusControl(filters.situacao, (situacao) => setFilters({ situacao }))}
        <FilterBar<FilterValues>
          values={values}
          onChange={apply}
          renderFilters={(draft, change) => (
            <>
              {employeeControl(draft.funcionario, (funcionario) => change({ funcionario }))}
              {kindControl(draft.tipo, (tipo) => change({ tipo }))}
            </>
          )}
          filterCount={4}
          activeCount={(filters.funcionario ? 1 : 0) + (filters.tipo ? 1 : 0)}
          isFiltered={isFiltered}
          onClear={clearAll}
        />
      </div>
    );
  }

  return (
    <div className="flex flex-col">
      <PageHeader
        title={EMPLOYEE_PAYMENTS_TEXTS.title}
        count={<ListCount text={total === undefined ? null : employeePaymentCountText(total)} />}
        description={EMPLOYEE_PAYMENTS_TEXTS.description}
        primaryAction={createLink}
      />
      <EmployeePaymentsNav />
      <div className="mb-4 flex flex-col gap-3">{filterArea}</div>
      {totals && total !== undefined && filters.situacao !== "canceled" && total > 0 ? (
        <p className={cn("mb-4 text-sm tabular-nums", payments.isPlaceholderData && "opacity-60")}>
          {totalLineText(totals.amount, status === "registered" ? total : null)}
        </p>
      ) : null}
      <p role="status" className="sr-only">
        {polite}
      </p>
      <DataTable<EmployeePayment>
        caption={EMPLOYEE_PAYMENTS_TEXTS.caption}
        columns={columns}
        data={payments.data?.data}
        total={total}
        getRowId={(payment) => payment.id}
        isPending={payments.isPending}
        isFetching={payments.isFetching}
        error={payments.error}
        onRetry={() => void payments.refetch()}
        empty={empty}
        pagination={{
          page: pagination.page,
          perPage: pagination.perPage,
          onPageChange: pagination.setPage,
          onPerPageChange: pagination.setPerPage,
        }}
        mobileRow={(payment) => (
          <div className={cn("flex flex-col gap-1", muted(payment))}>
            <div className="flex items-start justify-between gap-3">
              <TextLink href={employeePaymentPath(payment.id)} className="min-h-11 min-w-0 pt-2.5 wrap-anywhere">
                {employeeName(payment)}
              </TextLink>
              <RowActions label={menuLabel(payment)} actions={actions(payment)} />
            </div>
            <span className="text-sm text-muted-foreground">
              {`${paymentKindLine(payment.kind, payment.days)} · ${formatYearMonth(payment.reference_month)}`}
            </span>
            <span className="self-start text-sm">
              <PaymentValue payment={payment} />
            </span>
            <PaymentSituation payment={payment} today={today} />
          </div>
        )}
      />
      <CancelEmployeePaymentDialog
        target={canceling}
        open={confirming}
        onOpenChange={setConfirming}
        onCanceled={() => setCanceled(true)}
        onCloseAutoFocus={(event) => {
          if (!canceled) return;
          event.preventDefault();
          focusPageHeading();
        }}
      />
    </div>
  );
}

export function EmployeePaymentsPage() {
  const canRead = useCan("employee_payment:read");
  return canRead ? <EmployeePaymentsList /> : <ForbiddenState />;
}
