"use client";

import { Building2, CircleSlash, Coins, HandCoins } from "lucide-react";
import { parseAsString, parseAsStringLiteral, useQueryStates } from "nuqs";
import { useState, type ReactNode } from "react";

import { AttentionButton, AttentionStrip } from "@/components/shared/attention-strip";
import { DataTable, createDataTableColumnHelper } from "@/components/shared/data-table";
import { EmptyState } from "@/components/shared/empty-state";
import { FilterBar } from "@/components/shared/filter-bar";
import type { FilterChip } from "@/components/shared/filter-chips";
import { FilterSelect } from "@/components/shared/filter-select";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { DateTime, EmptyValue, Money } from "@/components/shared/formatted-values";
import { PageHeader } from "@/components/shared/page-header";
import { PartnerCombobox } from "@/components/shared/partner-combobox";
import { PeriodFilter } from "@/components/shared/period-filter";
import { FilterField } from "@/components/shared/filter-field";
import { useCan, useIsOwner } from "@/lib/account/active-company-context";
import { focusPageHeading } from "@/lib/focus-page-heading";
import { formatCount, formatMoney } from "@/lib/formatters";
import { useListFilters, usePaginationParams } from "@/lib/list-params";
import { usePageError } from "@/lib/page-hold";
import { periodDateParams, periodLabel, type PeriodValue, todayInBrasilia, usePeriodParams } from "@/lib/period";
import { cn } from "@/lib/utils";

import type { TitleListParams } from "../api/keys";
import { printedTotal, type CardBill } from "../api/card-bills";
import { listsCardBills, useOverdueTitles, useTitleRows, type Title, type TitleRow } from "../api/titles";
import { billTitle } from "../lib/card-bill-texts";
import { CARD_TEXTS } from "../lib/card-texts";
import {
  REMOVED_CATEGORY_LABEL,
  payeeLabel,
  TITLE_KIND_TEXTS,
  generatedTitleHint,
  titleCountText,
  titleOriginLabel,
  type TitleKind,
} from "../lib/labels";
import { useCategoryChipName, useMachineChipName, usePartnerChipName, usePlantingChipName } from "../lib/filter-names";
import { hiddenChips, phoneChips } from "../lib/phone-chips";
import { isForbidden } from "../lib/page-errors";
import {
  cardBillPath,
  historyPath,
  newTitlePath,
  purchaseRequestPath,
  titleEditPath,
  titleHref,
  titleOriginPath,
} from "../lib/paths";
import { takesNothingMore } from "../lib/no-longer-owed";
import { peopleToReimburse } from "../lib/paid-by-other";
import { toReimburseText } from "../lib/paid-by-other-texts";
import { useSettlementAdvice } from "../lib/settlement-advice";
import { GUIDES_TEXTS, isEmptiedGuide } from "../lib/withholding-guides";
import { TitleDocumentMarkers } from "../documents/components/document-indicators";
import { DOCUMENT_FILTER_TEXTS, documentFilterChips, documentFilterEmpty, documentFilterParams } from "../documents/lib/filters";
import { documentInfoOf } from "../documents/lib/info";
import { CategorySelect } from "./category-select";
import { CardBillStateBadge } from "./card-bill-parts";
import { TitleBadges } from "./finance-badges";
import { CreateLink, FilteredEmpty, ListCount } from "@/components/shared/list-parts";
import { MACHINE_TEXTS, MachineFilter } from "./machine-field";
import { PLANTING_TEXTS, PlantingFilter, useShowsPlanting } from "./planting-field";
import { PURCHASE_REQUEST_TEXTS } from "./purchase-request-value";
import { RemoveTitleDialog } from "./remove-title-dialog";
import { NotChargedDialog } from "./not-charged-dialog";
import { NoLongerOwedLine } from "./no-longer-owed-line";
import { canOfferNotCharged, listNotChargedAmount } from "../api/not-charged";
import { NOT_CHARGED_KIND_TEXTS, NOT_CHARGED_LIST_TEXTS, notChargedWordsOf } from "../lib/not-charged-texts";
import { RowActions, type RowAction } from "./row-actions";
import { SettlementDialog } from "./settlement-dialog";
import { TextLink } from "@/components/shared/text-link";
import { CREDIT_CARDS_OFFERED } from "../lib/credit-cards";
import { counterpartCompanyOf } from "../shared-accounts/intercompany";
import { shortText } from "../lib/text-limits";
import { TitleOrigin, useOriginHref } from "./title-origin";

export const DEFAULT_TITLE_PERIOD = "todos";

const PARTNER_FILTER_NOTE_ID = "titles-partner-filter-note";
const STATUSES = ["open", "overdue", "settled", "reversed", "todas"] as const;
type StatusFilter = (typeof STATUSES)[number];

const ORIGINS: Readonly<Record<TitleKind, readonly string[]>> = {
  payable: ["manual", "purchase", "freight", "input_purchase", "brokerage", "monthly_withholding", "employee_payment", "intercompany_payable", ...(CREDIT_CARDS_OFFERED ? ["intercompany_refund_payable"] : [])],
  receivable: ["manual", "sale", "fixation", "withdrawal", "intercompany_receivable", ...(CREDIT_CARDS_OFFERED ? ["intercompany_refund_receivable"] : [])],
};

type KindTexts = {
  description: string;
  newLabel: string;
  caption: string;
  emptyOpenText: string;
  emptyNoneTitle: string;
  emptyNoneText: string;
  icon: typeof HandCoins;
};

export const TITLES_TEXTS: Readonly<Record<TitleKind, KindTexts>> = {
  payable: {
    description:
      "O que a companhia tem a pagar, a mais urgente primeiro. Cada compra, insumo e frete gera uma conta aqui; você também registra as suas.",
    newLabel: "Nova conta a pagar",
    caption: "Lista de contas a pagar",
    emptyOpenText:
      "Tudo o que a companhia tinha para pagar foi pago. As contas já pagas aparecem em “Situação: Pagas”.",
    emptyNoneTitle: "Nenhuma conta a pagar ainda",
    emptyNoneText:
      "As contas a pagar nascem das compras de grão, dos insumos e dos fretes, ou você registra uma à mão.",
    icon: HandCoins,
  },
  receivable: {
    description:
      "O que a companhia tem a receber, a mais urgente primeiro. Cada venda, fixação e retirada gera uma conta aqui; você também registra as suas.",
    newLabel: "Nova conta a receber",
    caption: "Lista de contas a receber",
    emptyOpenText:
      "Tudo o que a companhia tinha para receber foi recebido. As contas já recebidas aparecem em “Situação: Recebidas”.",
    emptyNoneTitle: "Nenhuma conta a receber ainda",
    emptyNoneText:
      "As contas a receber nascem das vendas, das fixações e das retiradas, ou você registra uma à mão.",
    icon: Coins,
  },
};

export const TITLES_COMMON_TEXTS = {
  stripTitle: "Contas que precisam de você",
  seeOverdue: "Ver vencidas",
  emptyOpenTitle: "Nenhuma conta em aberto",
  filteredText:
    "Nenhuma conta corresponde aos filtros escolhidos. Confira o que você escolheu ou limpe os filtros.",
  hasSettlements: "Estorne as baixas antes.",
  periodLabel: "Vencimento",
  noPayeeNote: "Contas sem favorecido não aparecem quando você escolhe um parceiro.",
  noPayeeOrBillNote: "Contas sem favorecido e faturas de cartão não aparecem quando você escolhe um parceiro.",
  periodHelp: "Mostra as contas com alguma parcela que vence no período.",
};

export function overdueLine(kind: TitleKind, count: number, amount: number): string {
  const single = TITLE_KIND_TEXTS[kind].single;
  if (count === 1) return `1 ${single} está vencida, num total de ${formatMoney(amount)}.`;
  return `${formatCount(count)} ${TITLE_KIND_TEXTS[kind].listLower} estão vencidas, num total de ${formatMoney(amount)}.`;
}

export function totalsLine(open: number, overdue: number, total: number): string {
  const where = total === 1 ? "(na única conta do filtro)" : `(nas ${formatCount(total)} contas do filtro)`;
  const overduePart = overdue > 0 ? ` · Vencido ${formatMoney(overdue)}` : "";
  return `Em aberto ${formatMoney(open)}${overduePart} ${where}`;
}

const titleFilters = {
  situacao: parseAsStringLiteral(STATUSES),
  parceiro: parseAsString,
  categoria: parseAsString,
  origem: parseAsString,
  origem_id: parseAsString,
  plantio: parseAsString,
  maquina: parseAsString,
  comprovante: parseAsStringLiteral(["sem", "com"] as const),
  nota: parseAsStringLiteral(["sem", "com"] as const),
  divergencia: parseAsStringLiteral(["com"] as const),
  "nao-cobrado": parseAsStringLiteral(["sim"] as const),
};

const periodKeys = { periodo: parseAsString, de: parseAsString, ate: parseAsString };

type FilterValues = {
  period: PeriodValue;
  situacao: StatusFilter | null;
  parceiro: string | null;
  categoria: string | null;
  origem: string | null;
  plantio: string | null;
  maquina: string | null;
  comprovante: "sem" | "com" | null;
  nota: "sem" | "com" | null;
  divergencia: "com" | null;
  "nao-cobrado": "sim" | null;
};

function nextInstallment(title: Title) {
  return title.installments.find((installment) => installment.open > 0) ?? null;
}

const totalOf = ({ bill, title }: TitleRow) => (bill ? printedTotal(bill) : title?.amount);

function rowContent(row: TitleRow, ofTitle: (title: Title) => ReactNode, ofBill: (bill: CardBill) => ReactNode) {
  if (row.bill) return ofBill(row.bill);
  return row.title ? ofTitle(row.title) : null;
}

function billActions(bill: CardBill): RowAction[] {
  return [{ kind: "link", label: "Ver fatura", href: cardBillPath(bill.id) }];
}

const billMenuLabel = (bill: CardBill) => `Ações da ${billTitle(bill.card_name, bill.due_on)}`;

function BillLink({ bill, className }: { bill: CardBill; className?: string }) {
  return (
    <TextLink href={cardBillPath(bill.id)} className={cn("wrap-anywhere", className)}>
      {billTitle(bill.card_name, bill.due_on)}
    </TextLink>
  );
}

function BillDue({ bill }: { bill: CardBill }) {
  return (
    <span className={cn(bill.state === "overdue" && "text-destructive")}>
      <DateTime value={bill.due_on} format="date" />
    </span>
  );
}

function BillMobileRow({ bill }: { bill: CardBill }) {
  return (
    <div className="flex flex-col gap-1">
      <div className="flex items-start justify-between gap-3">
        <BillLink bill={bill} className="min-h-11 min-w-0 pt-2.5" />
        <RowActions label={billMenuLabel(bill)} actions={billActions(bill)} />
      </div>
      <span className="text-sm text-muted-foreground">{CARD_TEXTS.credit}</span>
      <span className="text-sm">
        {"Em aberto "}
        <Money value={bill.open_amount} />
      </span>
      <span className="text-sm text-muted-foreground">
        {"de "}
        <Money value={printedTotal(bill)} />
      </span>
      <CardBillStateBadge state={bill.state} />
    </div>
  );
}

function DueCell({ title }: { title: Title }) {
  const next = nextInstallment(title);
  if (!next || title.status === "settled") return <EmptyValue />;
  return (
    <span className="flex flex-col items-end">
      <span className={cn(title.overdue && "text-destructive")}>
        <DateTime value={title.next_due_on ?? next.due_on} format="date" />
      </span>
      <span className="text-sm text-muted-foreground">{`Parcela ${next.number} de ${title.installments.length}`}</span>
    </span>
  );
}

function ReversedAmount({ title, className }: { title: Title | null; className?: string }) {
  if (!title?.reversed_amount) return null;
  return (
    <span className={cn("text-sm text-muted-foreground tabular-nums", className)}>
      {`${GUIDES_TEXTS.reversed} ${formatMoney(title.reversed_amount)}`}
    </span>
  );
}

function useTitleActions(kind: TitleKind) {
  const canSettle = useCan("settlement:create");
  const canUpdate = useCan("title:update");
  const canDelete = useCan("title:delete");
  const canSeeHistory = useCan("change_record:read");
  const canReadPurchase = useCan("purchase:read");
  const canReadSale = useCan("sale:read");
  const canReadWithdrawal = useCan("withdrawal:read");
  const canReadFreight = useCan("freight:read");
  const canReadInputPurchase = useCan("input_purchase:read");
  const canReadCommissions = useCan("commission:read");
  const canReadRequests = useCan("purchase_request:read");
  const isOwner = useIsOwner();
  const advice = useSettlementAdvice();
  const canReadOrigin: Readonly<Record<string, boolean>> = {
    purchase: canReadPurchase,
    sale: canReadSale,
    sale_allocation: canReadSale,
    withdrawal: canReadWithdrawal,
    freight: canReadFreight,
    input_purchase: canReadInputPurchase,
    brokerage: canReadCommissions,
  };
  return (
    title: Title,
    handlers: { settle: () => void; remove: () => void; notCharge: () => void },
  ): RowAction[] => {
    const origin = titleOriginPath(title);
    const removeHint =
      title.origin !== "manual"
        ? generatedTitleHint(title.origin)
        : title.has_settlements
          ? advice(TITLES_COMMON_TEXTS.hasSettlements)
          : null;
    return [
      { kind: "link", label: "Ver conta", href: titleHref(title.id, kind) },
      ...(canSettle && title.status !== "settled" && title.status !== "reversed" && !takesNothingMore(title)
        ? [
            {
              kind: "select" as const,
              label: "Dar baixa",
              ariaLabel: `Dar baixa em ${shortText(title.description)}`,
              onSelect: handlers.settle,
            },
          ]
        : []),
      ...(canUpdate && !isEmptiedGuide(title)
        ? [{ kind: "link" as const, label: "Editar", href: titleEditPath(title.id, kind) }]
        : []),
      ...(origin && canReadOrigin[title.origin] ? [{ kind: "link" as const, label: "Ver origem", href: origin }] : []),
      ...(title.purchase_request_id && canReadRequests
        ? [
            {
              kind: "link" as const,
              label: PURCHASE_REQUEST_TEXTS.see,
              href: purchaseRequestPath(title.purchase_request_id),
            },
          ]
        : []),
      ...(canSeeHistory
        ? [{ kind: "link" as const, label: "Ver histórico", href: historyPath("title", title.id) }]
        : []),
      ...(canOfferNotCharged(title, isOwner)
        ? [
            {
              kind: "select" as const,
              label: NOT_CHARGED_KIND_TEXTS[kind].action,
              ariaLabel: NOT_CHARGED_KIND_TEXTS[kind].menuName(shortText(title.description)),
              onSelect: handlers.notCharge,
            },
          ]
        : []),
      ...(canDelete
        ? [
            {
              kind: "destructive" as const,
              label: "Remover",
              onSelect: handlers.remove,
              disabledHint: removeHint,
            },
          ]
        : []),
    ];
  };
}

function SecondLine({ title }: { title: Title }) {
  const company = counterpartCompanyOf(title);
  const reimbursed = peopleToReimburse(title);
  return (
    <span className="text-sm text-muted-foreground wrap-anywhere">
      {company ? (
        <>
          <Building2 aria-hidden="true" className="mr-1 inline size-3.5 align-text-bottom" />
          <span className="sr-only">companhia </span>
          {`${company} · ${title.category_name ?? REMOVED_CATEGORY_LABEL}`}
        </>
      ) : (
        `${payeeLabel(title)} · ${title.category_name ?? REMOVED_CATEGORY_LABEL}`
      )}
      {reimbursed.map((person) => ` · ${toReimburseText(person)}`)}
      {title.kind === "payable" && title.planting_name ? ` · ${title.planting_name}` : null}
    </span>
  );
}

function OriginLine({ title }: { title: Title }) {
  const href = useOriginHref(title);
  const label = titleOriginLabel(title.origin);
  return (
    <span className="text-sm text-muted-foreground">
      {href && title.origin !== "fixation" ? <TextLink href={href}>{label}</TextLink> : label}
    </span>
  );
}

function TitlesList({ kind, onSettle }: { kind: TitleKind; onSettle: (title: Title) => void }) {
  const texts = TITLES_TEXTS[kind];
  const kindTexts = TITLE_KIND_TEXTS[kind];
  const notChargedListTexts = NOT_CHARGED_LIST_TEXTS[kind];
  const canCreate = useCan("title:create");
  const pagination = usePaginationParams();
  const { filters, setFilters, clearFilters, activeKeys: listedKeys } = useListFilters(titleFilters);
  const [, setPeriodKeys] = useQueryStates(periodKeys);
  const period = usePeriodParams({ defaultPreset: DEFAULT_TITLE_PERIOD, kind: "due" });
  const [today] = useState(() => todayInBrasilia());
  const withPlanting = useShowsPlanting() && kind === "payable";
  const [linkedPlanting] = useState(() => filters.plantio !== null);
  const plantingFilter = withPlanting ? filters.plantio : null;
  const machineFilter = withPlanting ? filters.maquina : null;
  const activeKeys = listedKeys.filter(
    (key) => (key !== "plantio" || plantingFilter !== null) && (key !== "maquina" || machineFilter !== null),
  );
  const originOnly = filters.origem !== null && filters.origem_id !== null;
  const notChargedOnly = filters["nao-cobrado"] === "sim";
  const shownStatus: StatusFilter | null = filters.situacao ?? (originOnly || notChargedOnly ? "todas" : null);
  const status: StatusFilter = shownStatus ?? "open";
  const params: TitleListParams = {
    ...pagination.apiParams,
    kind,
    ...periodDateParams(period.value, today),
    ...(status !== "todas" ? { status } : {}),
    ...(filters.parceiro ? { partner_id: filters.parceiro } : {}),
    ...(filters.categoria ? { category_id: filters.categoria } : {}),
    ...(filters.origem ? { origin: filters.origem } : {}),
    ...(filters.origem && filters.origem_id ? { origin_id: filters.origem_id } : {}),
    ...(plantingFilter ? { planting_id: plantingFilter } : {}),
    ...(machineFilter ? { machine_id: machineFilter } : {}),
    ...documentFilterParams(filters),
    ...(notChargedOnly ? { not_charged: true } : {}),
  };
  const titles = useTitleRows(params);
  const titlesError = usePageError(titles);
  const overdue = useOverdueTitles(kind);
  const periodChanged = period.value.preset !== DEFAULT_TITLE_PERIOD;
  const isFiltered = activeKeys.length > 0 || periodChanged;
  const rows = titles.data?.data;
  const anyTitles = useTitleRows(
    { kind, page: 1, per_page: 1 },
    { enabled: !isFiltered && rows !== undefined && rows.length === 0 },
  );
  const partnerChipName = usePartnerChipName(filters.parceiro);
  const categoryChipName = useCategoryChipName(filters.categoria);
  const plantingChipName = usePlantingChipName(plantingFilter);
  const machineChipName = useMachineChipName(machineFilter);
  const actionsFor = useTitleActions(kind);
  const [removing, setRemoving] = useState<Title | null>(null);
  const [notCharging, setNotCharging] = useState<string | null>(null);
  const [confirming, setConfirming] = useState(false);
  const [removed, setRemoved] = useState(false);

  if (isForbidden(titlesError)) return <ForbiddenState />;

  const clearAll = () => {
    clearFilters();
    void setPeriodKeys(null);
  };

  const showOverdue = () => {
    setFilters({ situacao: "overdue" });
    period.setValue({ preset: "todos", from: null, to: null });
  };

  const overdueCount = overdue.data?.meta.total ?? 0;
  const stripLines =
    overdue.data && overdueCount > 0 && status !== "overdue"
      ? [
          {
            id: "overdue",
            text: overdueLine(kind, overdueCount, overdue.data.meta.totals.overdue_amount),
            actions: <AttentionButton onClick={showOverdue}>{TITLES_COMMON_TEXTS.seeOverdue}</AttentionButton>,
          },
        ]
      : [];

  const menuLabel = (title: Title) => `Ações da conta ${shortText(title.description)}`;
  const actions = (title: Title) =>
    actionsFor(title, {
      settle: () => onSettle(title),
      notCharge: () => setNotCharging(title.id),
      remove: () => {
        setRemoved(false);
        setRemoving(title);
        setConfirming(true);
      },
    });

  const helper = createDataTableColumnHelper<TitleRow>();
  const columns = helper.columns([
    helper.display({
      id: "title",
      header: "Conta",
      meta: { className: "whitespace-normal wrap-anywhere" },
      cell: (info) =>
        rowContent(
          info.row.original,
          (title) => (
            <span className="flex flex-col">
              <TextLink href={titleHref(title.id, kind)} className="wrap-anywhere">
                {shortText(title.description)}
              </TextLink>
              <SecondLine title={title} />
              <NoLongerOwedLine bill={title} />
              {notChargedOnly ? (
                <span className="text-sm tabular-nums text-muted-foreground xl:hidden">
                  {NOT_CHARGED_LIST_TEXTS[notChargedWordsOf(kind, title.origin)].line(listNotChargedAmount(title))}
                </span>
              ) : null}
              <span className="xl:hidden">
                <OriginLine title={title} />
              </span>
            </span>
          ),
          (bill) => (
            <span className="flex flex-col">
              <BillLink bill={bill} />
              <span className="text-sm text-muted-foreground">{CARD_TEXTS.credit}</span>
            </span>
          ),
        ),
    }),
    helper.display({
      id: "due",
      header: "Vencimento",
      meta: { align: "right" },
      cell: (info) =>
        rowContent(
          info.row.original,
          (title) => <DueCell title={title} />,
          (bill) => <BillDue bill={bill} />,
        ),
    }),
    helper.display({
      id: "amount",
      header: "Total",
      meta: { align: "right", className: "max-[90rem]:hidden" },
      cell: ({ row: { original } }) => (
        <span className="flex flex-col items-end">
          <Money value={totalOf(original)} />
          <ReversedAmount title={original.title} />
        </span>
      ),
    }),
    helper.display({
      id: "open",
      header: "Em aberto",
      meta: { align: "right" },
      cell: ({ row: { original } }) => {
        const open = (original.bill ?? original.title)?.open_amount;
        const total = totalOf(original);
        return (
          <span className="flex flex-col items-end">
            <Money value={open} />
            {total === open ? null : (
              <span className="text-sm text-muted-foreground min-[90rem]:hidden">
                {"de "}
                <Money value={total} />
              </span>
            )}
            <ReversedAmount title={original.title} className="min-[90rem]:hidden" />
          </span>
        );
      },
    }),
    ...(notChargedOnly
      ? [
          helper.display({
            id: "not_charged",
            header: notChargedListTexts.column,
            meta: { align: "right", className: "max-xl:hidden" },
            cell: (info) =>
              rowContent(
                info.row.original,
                (title) => {
                  const words = notChargedWordsOf(kind, title.origin);
                  const amount = listNotChargedAmount(title);
                  return words === kind ? (
                    <Money value={amount} />
                  ) : (
                    <span className="tabular-nums">{NOT_CHARGED_LIST_TEXTS[words].line(amount)}</span>
                  );
                },
                () => <EmptyValue />,
              ),
          }),
        ]
      : []),
    helper.display({
      id: "status",
      header: "Situação",
      cell: (info) =>
        rowContent(
          info.row.original,
          (title) => (
            <TitleBadges
              kind={kind}
              status={title.status}
              overdue={title.overdue}
              difference={title.difference_amount}
              reverted={title.origin_status === "reverted"}
              notChargedAmount={listNotChargedAmount(title)}
              offsetOnly={title.encontro_amount === title.settled_amount}
              origin={title.origin}
            />
          ),
          (bill) => <CardBillStateBadge state={bill.state} />,
        ),
    }),
    helper.display({
      id: "documents",
      header: "Documentos",
      cell: (info) =>
        rowContent(
          info.row.original,
          (title) => <TitleDocumentMarkers info={documentInfoOf(title)} />,
          () => <EmptyValue />,
        ),
    }),
    helper.display({
      id: "origin",
      header: "Origem",
      meta: { className: "max-xl:hidden" },
      cell: (info) =>
        rowContent(
          info.row.original,
          (title) => <TitleOrigin title={title} />,
          () => <EmptyValue />,
        ),
    }),
    helper.display({
      id: "actions",
      header: "Ações",
      meta: { align: "right", hiddenHeader: true },
      cell: (info) =>
        rowContent(
          info.row.original,
          (title) => <RowActions label={menuLabel(title)} actions={actions(title)} />,
          (bill) => <RowActions label={billMenuLabel(bill)} actions={billActions(bill)} />,
        ),
    }),
  ]);

  const total = titles.data?.meta.total;
  const totals = titles.data?.meta.totals;
  const createLink = canCreate ? <CreateLink href={newTitlePath(kind)}>{texts.newLabel}</CreateLink> : null;
  const neverHad = anyTitles.data?.meta.total === 0;
  const onlyNotCharged =
    notChargedOnly && !periodChanged && activeKeys.every((key) => key === "nao-cobrado");
  const empty = onlyNotCharged ? (
    <EmptyState
      icon={CircleSlash}
      title={notChargedListTexts.emptyTitle}
      description={notChargedListTexts.emptyText}
    />
  ) : isFiltered ? (
    <FilteredEmpty description={documentFilterEmpty(filters) ?? TITLES_COMMON_TEXTS.filteredText} onClear={clearAll} />
  ) : (
    <EmptyState
      icon={texts.icon}
      title={neverHad ? texts.emptyNoneTitle : TITLES_COMMON_TEXTS.emptyOpenTitle}
      description={neverHad ? texts.emptyNoneText : texts.emptyOpenText}
      action={createLink}
    />
  );

  const values: FilterValues = {
    period: period.value,
    situacao: shownStatus,
    parceiro: filters.parceiro,
    categoria: filters.categoria,
    origem: filters.origem,
    plantio: plantingFilter,
    maquina: machineFilter,
    comprovante: filters.comprovante,
    nota: filters.nota,
    divergencia: filters.divergencia,
    "nao-cobrado": filters["nao-cobrado"],
  };

  const apply = ({ period: nextPeriod, ...values }: FilterValues) => {
    const turnsOnNotCharged = values["nao-cobrado"] === "sim" && !notChargedOnly;
    const rest = turnsOnNotCharged ? { ...values, situacao: null } : values;
    setFilters(rest.origem === filters.origem ? rest : { ...rest, origem_id: null });
    if (nextPeriod !== period.value) period.setValue(nextPeriod);
  };

  const statusOptions = [
    { value: "overdue", label: "Vencidas" },
    { value: "settled", label: kindTexts.settledPlural },
    { value: "reversed", label: "Estornadas" },
    { value: "todas", label: "Todas" },
  ];
  const originOptions = ORIGINS[kind].map((origin) => ({ value: origin, label: titleOriginLabel(origin) }));


  const originChipLabel = filters.origem ? titleOriginLabel(filters.origem) : null;
  const linkChips: FilterChip[] = [
    ...(filters.origem && filters.origem_id
      ? [
          {
            key: "origem",
            label: `Só esta origem: ${titleOriginLabel(filters.origem)}`,
            onRemove: () => setFilters({ origem_id: null }),
          },
        ]
      : []),
    ...(linkedPlanting && plantingFilter
      ? [{ key: "plantio", label: PLANTING_TEXTS.chip, onRemove: () => setFilters({ plantio: null }) }]
      : []),
  ];

  const filterChips = [
    ...phoneChips([
    {
      key: "periodo",
      label: TITLES_COMMON_TEXTS.periodLabel,
      value: periodChanged ? periodLabel(period.value, TITLES_COMMON_TEXTS.periodLabel) : null,
      onRemove: () => period.setValue({ preset: DEFAULT_TITLE_PERIOD, from: null, to: null }),
    },
    {
      key: "situacao",
      label: "Situação",
      value: shownStatus === null || shownStatus === "open" ? null : (statusOptions.find((o) => o.value === shownStatus)?.label ?? null),
      onRemove: () => setFilters({ situacao: null }),
    },
    {
      key: "parceiro",
      label: "Parceiro",
      value: partnerChipName,
      onRemove: () => setFilters({ parceiro: null }),
    },
    ]),
    ...hiddenChips([
      {
        key: "categoria",
        label: "Categoria",
        value: categoryChipName,
        onRemove: () => setFilters({ categoria: null }),
      },
      {
        key: "origem",
        label: "Origem",
        value: originOnly ? null : originChipLabel,
        onRemove: () => setFilters({ origem: null, origem_id: null }),
      },
      {
        key: "plantio",
        label: PLANTING_TEXTS.label,
        value: linkedPlanting ? null : plantingChipName,
        onRemove: () => setFilters({ plantio: null }),
      },
      {
        key: "maquina",
        label: MACHINE_TEXTS.label,
        value: machineChipName,
        onRemove: () => setFilters({ maquina: null }),
      },
    ]),
    ...documentFilterChips(filters, setFilters),
    ...(notChargedOnly
      ? [{ key: "nao-cobrado", label: notChargedListTexts.only, onRemove: () => setFilters({ "nao-cobrado": null }) }]
      : []),
  ];
  const moreActiveCount =
    (filters.categoria ? 1 : 0) + (filters.origem ? 1 : 0) + (plantingFilter ? 1 : 0) + (machineFilter ? 1 : 0) +
    (filters.comprovante ? 1 : 0) + (filters.nota ? 1 : 0) + (filters.divergencia ? 1 : 0) +
    (notChargedOnly ? 1 : 0);

  const filterArea: ReactNode = (
    <FilterBar<FilterValues>
      values={values}
      onChange={apply}
      renderFilters={(draft, change) => (
        <>
          <FilterField kind="period">
            <PeriodFilter
              value={draft.period}
              kind="due"
              label={TITLES_COMMON_TEXTS.periodLabel}
              description={TITLES_COMMON_TEXTS.periodHelp}
              onChange={(next) => change({ period: next })}
            />
          </FilterField>
          <FilterField kind="select">
            <FilterSelect
              label="Situação"
              allLabel="Em aberto"
              options={statusOptions}
              value={draft.situacao === "open" ? null : draft.situacao}
              onChange={(next) => change({ situacao: STATUSES.find((each) => each === next) ?? null })}
            />
          </FilterField>
          <FilterField kind="combobox">
            <PartnerCombobox
              variant="filter"
              label="Parceiro"
              allOptionLabel="Todos os parceiros"
              value={draft.parceiro}
              onChange={(parceiro) => change({ parceiro })}
              {...(draft.parceiro && kind === "payable" ? { "aria-describedby": PARTNER_FILTER_NOTE_ID } : {})}
            />
            {draft.parceiro && kind === "payable" ? (
              <p id={PARTNER_FILTER_NOTE_ID} className="mt-1 text-sm text-muted-foreground">
                {listsCardBills(kind) ? TITLES_COMMON_TEXTS.noPayeeOrBillNote : TITLES_COMMON_TEXTS.noPayeeNote}
              </p>
            ) : null}
          </FilterField>
        </>
      )}
      renderMore={(draft, change) => (
        <>
          <FilterField kind="combobox">
            <CategorySelect
              variant="filter"
              kind={kindTexts.categoryKind}
              value={draft.categoria}
              onChange={(categoria) => change({ categoria })}
            />
          </FilterField>
          <FilterField kind="select">
            <FilterSelect
              label="Origem"
              allLabel="Todas"
              options={originOptions}
              value={draft.origem}
              onChange={(origem) => change({ origem })}
            />
          </FilterField>
          {withPlanting ? (
            <FilterField kind="combobox">
              <PlantingFilter value={draft.plantio} onChange={(plantio) => change({ plantio })} />
            </FilterField>
          ) : null}
          {withPlanting ? <MachineFilter value={draft.maquina} onChange={(maquina) => change({ maquina })} /> : null}
          <FilterField kind="select">
            <FilterSelect
              label={DOCUMENT_FILTER_TEXTS.receipt.label}
              allLabel={DOCUMENT_FILTER_TEXTS.receipt.all}
              options={DOCUMENT_FILTER_TEXTS.receipt.options}
              value={draft.comprovante}
              onChange={(next) => change({ comprovante: next === "sem" || next === "com" ? next : null })}
            />
          </FilterField>
          <FilterField kind="select">
            <FilterSelect
              label={DOCUMENT_FILTER_TEXTS.invoice.label}
              allLabel={DOCUMENT_FILTER_TEXTS.invoice.all}
              options={DOCUMENT_FILTER_TEXTS.invoice.options}
              value={draft.nota}
              onChange={(next) => change({ nota: next === "sem" || next === "com" ? next : null })}
            />
          </FilterField>
          <FilterField kind="select">
            <FilterSelect
              label={DOCUMENT_FILTER_TEXTS.mismatch.label}
              allLabel={DOCUMENT_FILTER_TEXTS.mismatch.all}
              options={DOCUMENT_FILTER_TEXTS.mismatch.options}
              value={draft.divergencia}
              onChange={(next) => change({ divergencia: next === "com" ? next : null })}
            />
          </FilterField>
          <FilterField kind="select">
            <FilterSelect
              label={notChargedListTexts.filter}
              allLabel={notChargedListTexts.all}
              options={[{ value: "sim", label: notChargedListTexts.only }]}
              value={draft["nao-cobrado"]}
              onChange={(next) => change({ "nao-cobrado": next === "sim" ? next : null })}
            />
          </FilterField>
        </>
      )}
      moreActiveCount={moreActiveCount}
      chips={[...linkChips, ...filterChips]}
      filterCount={9 + (withPlanting ? 2 : 0)}
      activeCount={activeKeys.filter((key) => key !== "origem_id").length + (periodChanged ? 1 : 0)}
      isFiltered={isFiltered}
      onClear={clearAll}
    />
  );

  const stripReady = !overdue.isPending || overdue.isError;

  return (
    <div className="flex flex-col">
      <PageHeader
        title={kindTexts.list}
        count={<ListCount text={total === undefined ? null : titleCountText(total)} />}
        description={texts.description}
        primaryAction={createLink}
      />
      <AttentionStrip title={TITLES_COMMON_TEXTS.stripTitle} lines={stripLines} className="mb-4" />
      <div className="mb-2 flex flex-col gap-3">
        {filterArea}
      </div>
      {totals && total !== undefined && status !== "settled" && status !== "reversed" ? (
        <p
          className={cn("mb-4 text-sm tabular-nums", titles.isPlaceholderData && "opacity-60")}
          aria-busy={titles.isPlaceholderData || undefined}
        >
          {totalsLine(totals.open_amount, totals.overdue_amount, total)}
        </p>
      ) : (
        <div className="mb-2" />
      )}
      <DataTable<TitleRow>
        caption={texts.caption}
        columns={columns}
        data={stripReady ? rows : undefined}
        total={total}
        getRowId={(row) => (row.bill ?? row.title)?.id ?? row.type}
        isPending={titles.isPending || !stripReady}
        isFetching={titles.isFetching}
        error={titles.error}
        onRetry={() => void titles.refetch()}
        empty={empty}
        pagination={{
          page: pagination.page,
          perPage: pagination.perPage,
          onPageChange: pagination.setPage,
          onPerPageChange: pagination.setPerPage,
        }}
        mobileRow={({ title, bill }) => {
          if (bill) return <BillMobileRow bill={bill} />;
          if (!title) return null;
          const next = nextInstallment(title);
          return (
            <div className="flex flex-col gap-1">
              <div className="flex items-start justify-between gap-3">
                <TextLink
                  href={titleHref(title.id, kind)}
                  className="min-h-11 min-w-0 pt-2.5 wrap-anywhere"
                >
                  {shortText(title.description)}
                </TextLink>
                <RowActions label={menuLabel(title)} actions={actions(title)} />
              </div>
              <SecondLine title={title} />
              <NoLongerOwedLine bill={title} />
              {next && title.status !== "settled" ? (
                <span className={cn("text-sm", title.overdue && "text-destructive")}>
                  {"Vence "}
                  <DateTime value={title.next_due_on ?? next.due_on} format="date" />
                  {` · Parcela ${next.number} de ${title.installments.length}`}
                </span>
              ) : null}
              <span className="text-sm">
                {"Em aberto "}
                <Money value={title.open_amount} />
              </span>
              <span className="text-sm text-muted-foreground">
                {"de "}
                <Money value={title.amount} />
              </span>
              <ReversedAmount title={title} />
              <TitleBadges
                kind={kind}
                status={title.status}
                overdue={title.overdue}
                difference={title.difference_amount}
                reverted={title.origin_status === "reverted"}
                notChargedAmount={listNotChargedAmount(title)}
                offsetOnly={title.encontro_amount === title.settled_amount}
                origin={title.origin}
              />
              <TitleDocumentMarkers info={documentInfoOf(title)} />
            </div>
          );
        }}
      />
      <NotChargedDialog
        titleId={notCharging}
        onOpenChange={(open) => {
          if (!open) setNotCharging(null);
        }}
      />
      <RemoveTitleDialog
        target={removing}
        open={confirming}
        onOpenChange={setConfirming}
        onRemoved={() => setRemoved(true)}
        onGone={() => {
          setConfirming(false);
          void titles.refetch();
        }}
        onCloseAutoFocus={(event) => {
          if (!removed) return;
          event.preventDefault();
          focusPageHeading();
        }}
      />
    </div>
  );
}

export function TitlesPage({ kind }: { kind: TitleKind }) {
  const canRead = useCan("title:read");
  const [settling, setSettling] = useState<Title | null>(null);
  return (
    <>
      {canRead ? <TitlesList kind={kind} onSettle={setSettling} /> : <ForbiddenState />}
      <SettlementDialog
        open={settling !== null}
        onOpenChange={(open) => {
          if (!open) setSettling(null);
        }}
        title={settling}
      />
    </>
  );
}
