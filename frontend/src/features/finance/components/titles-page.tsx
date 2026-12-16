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
import { periodDateParams, periodLabel, type PeriodValue, todayInBrasilia, usePeriodParams } from "@/lib/period";
import { cn } from "@/lib/utils";

import type { TitleListParams } from "../api/keys";
import { useOverdueTitles, useTitles, type Title } from "../api/titles";
import {
  REMOVED_CATEGORY_LABEL,
  payeeLabel,
  TITLE_KIND_TEXTS,
  generatedTitleHint,
  titleCountText,
  titleOriginLabel,
  type TitleKind,
} from "../lib/labels";
import { useCategoryChipName, usePartnerChipName, usePlantingChipName } from "../lib/filter-names";
import { hiddenChips, phoneChips } from "../lib/phone-chips";
import { isForbidden } from "../lib/page-errors";
import { historyPath, newTitlePath, originPath, titleEditPath, titleHref } from "../lib/paths";
import { TitleDocumentMarkers } from "../documents/components/document-indicators";
import { DOCUMENT_FILTER_TEXTS, documentFilterChips, documentFilterEmpty, documentFilterParams } from "../documents/lib/filters";
import { documentInfoOf } from "../documents/lib/info";
import { CategorySelect } from "./category-select";
import { TitleBadges } from "./finance-badges";
import { CreateLink, FilteredEmpty, ListCount } from "@/components/shared/list-parts";
import { PLANTING_TEXTS, PlantingFilter, useShowsPlanting } from "./planting-field";
import { RemoveTitleDialog } from "./remove-title-dialog";
import { NotChargedDialog } from "./not-charged-dialog";
import { EncontroDialog } from "./encontro-dialog";
import { canOfferEncontro } from "../api/encontros";
import { ENCONTRO_DIALOG_TEXTS } from "../lib/encontro-texts";
import { canOfferNotCharged, listNotChargedAmount } from "../api/not-charged";
import { NOT_CHARGED_KIND_TEXTS, NOT_CHARGED_LIST_TEXTS } from "../lib/not-charged-texts";
import { RowActions, type RowAction } from "./row-actions";
import { SettlementDialog } from "./settlement-dialog";
import { TextLink } from "@/components/shared/text-link";
import { counterpartCompanyOf } from "../shared-accounts/intercompany";
import { TitleOrigin, useOriginHref } from "./title-origin";

export const DEFAULT_TITLE_PERIOD = "todos";

const PARTNER_FILTER_NOTE_ID = "titles-partner-filter-note";
const STATUSES = ["open", "overdue", "settled", "todas"] as const;
type StatusFilter = (typeof STATUSES)[number];

const ORIGINS: Readonly<Record<TitleKind, readonly string[]>> = {
  payable: ["manual", "purchase", "freight", "input_purchase", "brokerage", "monthly_withholding", "employee_payment", "intercompany_payable"],
  receivable: ["manual", "sale", "fixation", "withdrawal", "intercompany_receivable"],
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
      "Tudo o que a companhia tinha para pagar foi pago. As contas já pagas aparecem em «Situação: Pagas».",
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
      "Tudo o que a companhia tinha para receber foi recebido. As contas já recebidas aparecem em «Situação: Recebidas».",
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
  comprovante: "sem" | "com" | null;
  nota: "sem" | "com" | null;
  divergencia: "com" | null;
  "nao-cobrado": "sim" | null;
};

function nextInstallment(title: Title) {
  return title.installments.find((installment) => installment.open > 0) ?? null;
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
  const isOwner = useIsOwner();
  const canReadOrigin: Readonly<Record<string, boolean>> = {
    purchase: canReadPurchase,
    sale: canReadSale,
    withdrawal: canReadWithdrawal,
    freight: canReadFreight,
    input_purchase: canReadInputPurchase,
    brokerage: canReadCommissions,
  };
  return (
    title: Title,
    handlers: { settle: () => void; remove: () => void; notCharge: () => void; encontro: () => void },
  ): RowAction[] => {
    const origin = originPath(title.origin, title.origin_id);
    const removeHint =
      title.origin !== "manual"
        ? generatedTitleHint(title.origin)
        : title.has_settlements
          ? TITLES_COMMON_TEXTS.hasSettlements
          : null;
    return [
      { kind: "link", label: "Ver conta", href: titleHref(title.id, kind) },
      ...(canSettle && title.status !== "settled"
        ? [
            {
              kind: "select" as const,
              label: "Dar baixa",
              ariaLabel: `Dar baixa em ${title.description}`,
              onSelect: handlers.settle,
            },
          ]
        : []),
      ...(canUpdate ? [{ kind: "link" as const, label: "Editar", href: titleEditPath(title.id, kind) }] : []),
      ...(origin && canReadOrigin[title.origin] ? [{ kind: "link" as const, label: "Ver origem", href: origin }] : []),
      ...(canSeeHistory
        ? [{ kind: "link" as const, label: "Ver histórico", href: historyPath("title", title.id) }]
        : []),
      ...(canOfferEncontro(title, { canCreate: canSettle, isOwner })
        ? [
            {
              kind: "select" as const,
              label: ENCONTRO_DIALOG_TEXTS.action,
              ariaLabel: ENCONTRO_DIALOG_TEXTS.menuName(title.description),
              onSelect: handlers.encontro,
            },
          ]
        : []),
      ...(canOfferNotCharged(title, isOwner)
        ? [
            {
              kind: "select" as const,
              label: NOT_CHARGED_KIND_TEXTS[kind].action,
              ariaLabel: NOT_CHARGED_KIND_TEXTS[kind].menuName(title.description),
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

function TitlesList({ kind }: { kind: TitleKind }) {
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
  const activeKeys = listedKeys.filter((key) => key !== "plantio" || plantingFilter !== null);
  const originOnly = filters.origem !== null && filters.origem_id !== null;
  const notChargedOnly = filters["nao-cobrado"] === "sim";
  const shownStatus: StatusFilter | null = filters.situacao ?? (originOnly || notChargedOnly ? "todas" : null);
  const status: StatusFilter = shownStatus ?? "open";
  const params: TitleListParams & { not_charged?: boolean } = {
    ...pagination.apiParams,
    kind,
    ...periodDateParams(period.value, today),
    ...(status !== "todas" ? { status } : {}),
    ...(filters.parceiro ? { partner_id: filters.parceiro } : {}),
    ...(filters.categoria ? { category_id: filters.categoria } : {}),
    ...(filters.origem ? { origin: filters.origem } : {}),
    ...(filters.origem && filters.origem_id ? { origin_id: filters.origem_id } : {}),
    ...(plantingFilter ? { planting_id: plantingFilter } : {}),
    ...documentFilterParams(filters),
    ...(notChargedOnly ? { not_charged: true } : {}),
  };
  const titles = useTitles(params);
  const overdue = useOverdueTitles(kind);
  const periodChanged = period.value.preset !== DEFAULT_TITLE_PERIOD;
  const isFiltered = activeKeys.length > 0 || periodChanged;
  const rows = titles.data?.data;
  const anyTitles = useTitles(
    { kind, page: 1, per_page: 1 },
    { enabled: !isFiltered && rows !== undefined && rows.length === 0 },
  );
  const partnerChipName = usePartnerChipName(filters.parceiro);
  const categoryChipName = useCategoryChipName(filters.categoria);
  const plantingChipName = usePlantingChipName(plantingFilter);
  const actionsFor = useTitleActions(kind);
  const [settling, setSettling] = useState<Title | null>(null);
  const [removing, setRemoving] = useState<Title | null>(null);
  const [notCharging, setNotCharging] = useState<string | null>(null);
  const [encontroOf, setEncontroOf] = useState<string | null>(null);
  const [confirming, setConfirming] = useState(false);
  const [removed, setRemoved] = useState(false);

  if (isForbidden(titles.error)) return <ForbiddenState />;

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

  const menuLabel = (title: Title) => `Ações da conta ${title.description}`;
  const actions = (title: Title) =>
    actionsFor(title, {
      settle: () => setSettling(title),
      notCharge: () => setNotCharging(title.id),
      encontro: () => setEncontroOf(title.id),
      remove: () => {
        setRemoved(false);
        setRemoving(title);
        setConfirming(true);
      },
    });

  const helper = createDataTableColumnHelper<Title>();
  const columns = helper.columns([
    helper.display({
      id: "title",
      header: "Conta",
      meta: { className: "whitespace-normal wrap-anywhere" },
      cell: (info) => (
        <span className="flex flex-col">
          <TextLink href={titleHref(info.row.original.id, kind)} className="wrap-anywhere">
            {info.row.original.description}
          </TextLink>
          <SecondLine title={info.row.original} />
          {notChargedOnly ? (
            <span className="text-sm tabular-nums text-muted-foreground xl:hidden">
              {notChargedListTexts.line(listNotChargedAmount(info.row.original))}
            </span>
          ) : null}
          <span className="xl:hidden">
            <OriginLine title={info.row.original} />
          </span>
        </span>
      ),
    }),
    helper.display({
      id: "due",
      header: "Vencimento",
      meta: { align: "right" },
      cell: (info) => <DueCell title={info.row.original} />,
    }),
    helper.display({
      id: "amount",
      header: "Total",
      meta: { align: "right" },
      cell: (info) => (
        <span className="flex flex-col items-end">
          <Money value={info.row.original.amount} />
          <span className="text-sm text-muted-foreground lg:hidden">
            <Money value={info.row.original.open_amount} />
          </span>
        </span>
      ),
    }),
    helper.display({
      id: "open",
      header: "Em aberto",
      meta: { align: "right", className: "max-lg:hidden" },
      cell: (info) => <Money value={info.row.original.open_amount} />,
    }),
    ...(notChargedOnly
      ? [
          helper.display({
            id: "not_charged",
            header: notChargedListTexts.column,
            meta: { align: "right", className: "max-xl:hidden" },
            cell: (info) => <Money value={listNotChargedAmount(info.row.original)} />,
          }),
        ]
      : []),
    helper.display({
      id: "status",
      header: "Situação",
      cell: (info) => (
        <TitleBadges
          kind={kind}
          status={info.row.original.status}
          overdue={info.row.original.overdue}
          reverted={info.row.original.origin_status === "reverted"}
          notChargedAmount={listNotChargedAmount(info.row.original)}
        />
      ),
    }),
    helper.display({
      id: "documents",
      header: "Documentos",
      cell: (info) => <TitleDocumentMarkers info={documentInfoOf(info.row.original)} />,
    }),
    helper.display({
      id: "origin",
      header: "Origem",
      meta: { className: "max-xl:hidden" },
      cell: (info) => <TitleOrigin title={info.row.original} />,
    }),
    helper.display({
      id: "actions",
      header: "Ações",
      meta: { align: "right", hiddenHeader: true },
      cell: (info) => <RowActions label={menuLabel(info.row.original)} actions={actions(info.row.original)} />,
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
    ]),
    ...documentFilterChips(filters, setFilters),
    ...(notChargedOnly
      ? [{ key: "nao-cobrado", label: notChargedListTexts.only, onRemove: () => setFilters({ "nao-cobrado": null }) }]
      : []),
  ];
  const moreActiveCount =
    (filters.categoria ? 1 : 0) + (filters.origem ? 1 : 0) + (plantingFilter ? 1 : 0) +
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
                Contas sem favorecido não aparecem quando você escolhe um parceiro.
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
      filterCount={9 + (withPlanting ? 1 : 0)}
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
      {totals && total !== undefined && status !== "settled" ? (
        <p
          className={cn("mb-4 text-sm tabular-nums", titles.isPlaceholderData && "opacity-60")}
          aria-busy={titles.isPlaceholderData || undefined}
        >
          {totalsLine(totals.open_amount, totals.overdue_amount, total)}
        </p>
      ) : (
        <div className="mb-2" />
      )}
      <DataTable<Title>
        caption={texts.caption}
        columns={columns}
        data={stripReady ? rows : undefined}
        total={total}
        getRowId={(title) => title.id}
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
        mobileRow={(title) => {
          const next = nextInstallment(title);
          return (
            <div className="flex flex-col gap-1">
              <div className="flex items-start justify-between gap-3">
                <TextLink
                  href={titleHref(title.id, kind)}
                  className="min-h-11 min-w-0 pt-2.5 wrap-anywhere"
                >
                  {title.description}
                </TextLink>
                <RowActions label={menuLabel(title)} actions={actions(title)} />
              </div>
              <SecondLine title={title} />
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
              <TitleBadges
                kind={kind}
                status={title.status}
                overdue={title.overdue}
                reverted={title.origin_status === "reverted"}
                notChargedAmount={listNotChargedAmount(title)}
              />
              <TitleDocumentMarkers info={documentInfoOf(title)} />
            </div>
          );
        }}
      />
      <SettlementDialog
        open={settling !== null}
        onOpenChange={(open) => {
          if (!open) setSettling(null);
        }}
        title={settling}
      />
      <EncontroDialog
        titleId={encontroOf}
        onOpenChange={(open) => {
          if (!open) setEncontroOf(null);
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
  return canRead ? <TitlesList kind={kind} /> : <ForbiddenState />;
}
