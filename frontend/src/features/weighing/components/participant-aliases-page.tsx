"use client";

import { Link2 } from "lucide-react";
import { parseAsString, parseAsStringLiteral } from "nuqs";
import { useState } from "react";

import { DataTable, createDataTableColumnHelper } from "@/components/shared/data-table";
import { EmptyState } from "@/components/shared/empty-state";
import { FilterBar } from "@/components/shared/filter-bar";
import { FilterField } from "@/components/shared/filter-field";
import { FilterSelect } from "@/components/shared/filter-select";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { PageHeader } from "@/components/shared/page-header";
import { PartnerCombobox } from "@/components/shared/partner-combobox";
import { SearchInput } from "@/components/shared/search-input";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { useCan } from "@/lib/account/active-company-context";
import { CHIP_NAME_LOADING, CHIP_NAME_UNKNOWN } from "@/lib/chip-name";
import { phoneChips } from "@/lib/filter-chip-sources";
import { focusPageHeading } from "@/lib/focus-page-heading";
import { searchParser, useListFilters, usePaginationParams } from "@/lib/list-params";
import { usePartnerChipName } from "@/lib/record-chip-names";
import { PARTNER_TYPES } from "@/lib/records/partners";

import {
  useParticipantAliases,
  type ParticipantAlias,
  type ParticipantAliasListParams,
} from "../api/aliases";
import {
  OWN_STOCK_LABEL,
  PARTNER_TYPE_LABELS,
  REMOVED_PARTNER,
  ROLE_FILTER_ORDER,
  TICKETS_PATH,
  auditHref,
  codeCountText,
  codesFoundText,
} from "../lib/labels";
import { isForbidden } from "../lib/page-errors";
import { ActionsMenu, type MenuEntry } from "@/components/shared/actions-menu";
import {
  CodesNav,
  InlineLinkButton,
  LINK_FILTER_VALUES,
  LINK_OPTIONS,
  LinkFilterSelect,
  type LinkFilter,
  NameOnScale,
  ScaleFilter,
  codeMenuLabel,
  linkedParam,
  useScaleOptions,
} from "./codes-parts";
import {
  LinkAliasDialog,
  UnlinkAliasDialog,
  isLinked,
  participantCodeOf,
  type LinkCode,
} from "./link-alias-dialog";
import { FilteredEmpty, FoundAnnouncement } from "@/components/shared/list-parts";
import { NotLinkedBadge } from "./ticket-badges";
import { TextLink } from "@/components/shared/text-link";

export const PARTICIPANTS_DESCRIPTION =
  "Cada pessoa ou empresa cadastrada na balança tem um código. Vincule cada código ao parceiro do sistema. A mesma pessoa com dois códigos (Marco e Marco Antonio) tem dois vínculos para o mesmo parceiro.";
export const PRODUCER_NOTE =
  "Um produtor sem vínculo impede os tickets dele de entrar no estoque. Os outros papéis podem ficar sem vínculo.";

const participantFilters = {
  busca: searchParser,
  vinculado: parseAsStringLiteral(LINK_FILTER_VALUES).withDefault("false"),
  papel: parseAsStringLiteral(PARTNER_TYPES),
  balanca: parseAsString,
  parceiro: parseAsString,
};

const ROLE_OPTIONS = ROLE_FILTER_ORDER.map((value) => ({ value, label: PARTNER_TYPE_LABELS[value] }));

type FilterValues = {
  vinculado: LinkFilter;
  papel: (typeof PARTNER_TYPES)[number] | null;
  balanca: string | null;
  parceiro: string | null;
};

function LinkState({ alias }: { alias: ParticipantAlias }) {
  const canOpen = useCan("partner:read");
  if (alias.own_stock) return <>{OWN_STOCK_LABEL}</>;
  if (alias.partner_id === null) return <NotLinkedBadge blocking={alias.partner_type === "producer"} />;
  if (alias.partner_name === null) return <span className="text-muted-foreground">{REMOVED_PARTNER}</span>;
  return canOpen ? (
    <TextLink href={`/parceiros/${alias.partner_id}`}>{alias.partner_name}</TextLink>
  ) : (
    <>{alias.partner_name}</>
  );
}

type Action = { code: LinkCode; mode: "link" | "unlink" };

function ParticipantsList() {
  const canUpdate = useCan("participant_alias:update");
  const canSeeTickets = useCan("ticket:read");
  const canSeeHistory = useCan("change_record:read");
  const pagination = usePaginationParams();
  const { filters, setFilters, clearFilters, activeKeys } = useListFilters(participantFilters);
  const scales = useScaleOptions();
  const linkedName = usePartnerChipName(filters.parceiro);
  const scaleName = filters.balanca
    ? (scales.options.find((option) => option.value === filters.balanca)?.label ??
      (scales.pending ? CHIP_NAME_LOADING : CHIP_NAME_UNKNOWN))
    : null;
  const [action, setAction] = useState<Action | null>(null);
  const [open, setOpen] = useState(false);
  const [leftList, setLeftList] = useState(false);

  const params: ParticipantAliasListParams = {
    ...pagination.apiParams,
    ...linkedParam(filters.vinculado),
    ...(filters.busca ? { search: filters.busca } : {}),
    ...(filters.papel ? { partner_type: filters.papel } : {}),
    ...(filters.balanca ? { scale_id: filters.balanca } : {}),
    ...(filters.parceiro ? { partner_id: filters.parceiro } : {}),
  };
  const aliases = useParticipantAliases(params);

  if (isForbidden(aliases.error)) return <ForbiddenState />;

  const others = activeKeys.filter((key) => key !== "vinculado");
  const isFiltered = activeKeys.length > 0;
  const total = aliases.data?.meta.total;

  const start = (alias: ParticipantAlias, mode: Action["mode"]) => {
    setLeftList(false);
    setAction({ code: participantCodeOf(alias), mode });
    setOpen(true);
  };

  const entriesFor = (alias: ParticipantAlias): MenuEntry[] => {
    const linked = isLinked(participantCodeOf(alias));
    return [
      ...(canUpdate
        ? [
            {
              kind: "action" as const,
              label: linked ? "Trocar vínculo" : "Vincular",
              onSelect: () => start(alias, "link"),
            },
          ]
        : []),
      ...(canUpdate && linked
        ? [{ kind: "action" as const, label: "Desfazer vínculo", onSelect: () => start(alias, "unlink") }]
        : []),
      ...(canSeeTickets
        ? [
            {
              kind: "link" as const,
              label: "Ver tickets",
              href: `${TICKETS_PATH}?participante=${alias.id}&periodo=todos`,
            },
          ]
        : []),
      ...(canSeeHistory
        ? [{ kind: "link" as const, label: "Ver histórico", href: auditHref("participant_alias", alias.id) }]
        : []),
    ];
  };

  const linkCell = (alias: ParticipantAlias, full?: boolean) => (
    <span className="flex flex-col items-start gap-1.5">
      <LinkState alias={alias} />
      {canUpdate ? (
        <InlineLinkButton code={participantCodeOf(alias)} onLink={() => start(alias, "link")} full={full} />
      ) : null}
    </span>
  );

  const helper = createDataTableColumnHelper<ParticipantAlias>();
  const columns = helper.columns([
    helper.display({
      id: "name",
      header: "Na balança",
      meta: { className: "whitespace-normal" },
      cell: (info) => (
        <NameOnScale
          name={info.row.original.name}
          code={info.row.original.external_id}
          extra={
            info.row.original.scale_name ? (
              <span className="text-sm text-muted-foreground lg:hidden">{info.row.original.scale_name}</span>
            ) : null
          }
        />
      ),
    }),
    helper.display({
      id: "role",
      header: "Papel",
      cell: (info) => <Badge variant="outline">{PARTNER_TYPE_LABELS[info.row.original.partner_type]}</Badge>,
    }),
    helper.display({
      id: "scale",
      header: "Balança",
      meta: { className: "whitespace-normal max-lg:hidden" },
      cell: (info) => info.row.original.scale_name,
    }),
    helper.display({
      id: "link",
      header: "Vínculo",
      meta: { className: "whitespace-normal" },
      cell: (info) => linkCell(info.row.original),
    }),
    helper.display({
      id: "actions",
      header: "Ações",
      meta: { align: "right", hiddenHeader: true },
      cell: (info) => (
        <ActionsMenu
          label={codeMenuLabel(participantCodeOf(info.row.original))}
          entries={entriesFor(info.row.original)}
        />
      ),
    }),
  ]);

  const showAll = () => setFilters({ vinculado: "todos" });
  const empty =
    others.length === 0 && filters.vinculado === "false" ? (
      <EmptyState
        icon={Link2}
        title="Nenhum código sem vínculo"
        description="Todos os participantes que a balança já enviou estão vinculados. Quando chegar um novo, ele aparece aqui."
        action={
          <Button type="button" variant="outline" onClick={showAll}>
            Ver todos os códigos
          </Button>
        }
      />
    ) : others.length === 0 && filters.vinculado === "todos" ? (
      <EmptyState
        icon={Link2}
        title="Nenhum participante ainda"
        description="Os participantes aparecem aqui quando chega o primeiro ticket que os usa. Só a balança cria os códigos; aqui você vincula cada um a um parceiro."
      />
    ) : (
      <FilteredEmpty
        description="Nenhum código corresponde à busca ou aos filtros escolhidos. Confira o que você digitou ou limpe os filtros."
        onClear={clearFilters}
      />
    );

  return (
    <div className="flex flex-col">
      <PageHeader
        title="Participantes da balança"
        count={total === undefined ? undefined : codeCountText(total, filters.vinculado === "false")}
        description={PARTICIPANTS_DESCRIPTION}
      />
      <CodesNav />
      <FoundAnnouncement
        text={isFiltered && total !== undefined && !aliases.isFetching ? codesFoundText(total) : ""}
      />
      <div className="mb-4 flex flex-col gap-3">
        <FilterBar<FilterValues>
          search={
            <SearchInput
              value={filters.busca}
              onSearch={(busca) => setFilters({ busca: busca || null })}
              label="Buscar participantes"
              placeholder="Buscar pelo nome ou código na balança"
            />
          }
          values={{ vinculado: filters.vinculado, papel: filters.papel, balanca: filters.balanca, parceiro: filters.parceiro }}
          onChange={(next) =>
            setFilters({
              ...next,
              ...(next.parceiro && next.parceiro !== filters.parceiro && next.vinculado === "false"
                ? { vinculado: "true" as const }
                : {}),
            })
          }
          renderFilters={(draft, change) => (
            <>
              <FilterField kind="select">
                <LinkFilterSelect value={draft.vinculado} onChange={(vinculado) => change({ vinculado })} />
              </FilterField>
              <FilterField kind="select">
                <FilterSelect
                  label="Papel"
                  allLabel="Todos"
                  options={ROLE_OPTIONS}
                  value={draft.papel}
                  onChange={(next) => change({ papel: PARTNER_TYPES.find((type) => type === next) ?? null })}
                />
              </FilterField>
              {scales.show ? (
                <FilterField kind="select">
                  <ScaleFilter value={draft.balanca} options={scales.options} onChange={(balanca) => change({ balanca })} />
                </FilterField>
              ) : null}
              <FilterField kind="combobox">
                <PartnerCombobox
                  variant="filter"
                  label="Parceiro"
                  allOptionLabel="Todos os parceiros"
                  value={draft.parceiro}
                  onChange={(parceiro) => change({ parceiro })}
                />
              </FilterField>
            </>
          )}
          chips={phoneChips([
            {
              key: "vinculado",
              label: "Vínculo",
              value:
                filters.vinculado === "false"
                  ? null
                  : (LINK_OPTIONS.find((option) => option.value === filters.vinculado)?.label ?? null),
              onRemove: () => setFilters({ vinculado: null }),
            },
            {
              key: "papel",
              label: "Papel",
              value: filters.papel ? PARTNER_TYPE_LABELS[filters.papel] : null,
              onRemove: () => setFilters({ papel: null }),
            },
            {
              key: "balanca",
              label: "Balança",
              value: scaleName,
              onRemove: () => setFilters({ balanca: null }),
            },
            { key: "parceiro", label: "Parceiro", value: linkedName, onRemove: () => setFilters({ parceiro: null }) },
          ])}
          filterCount={scales.show ? 4 : 3}
          activeCount={activeKeys.filter((key) => key !== "busca").length}
          isFiltered={isFiltered}
          onClear={clearFilters}
        />
        <p className="text-sm text-muted-foreground">{PRODUCER_NOTE}</p>
      </div>
      <DataTable<ParticipantAlias>
        caption="Códigos de participantes da balança"
        columns={columns}
        data={aliases.data?.data}
        total={total}
        getRowId={(alias) => alias.id}
        isPending={aliases.isPending}
        isFetching={aliases.isFetching}
        error={aliases.error}
        onRetry={() => void aliases.refetch()}
        empty={empty}
        pagination={{
          page: pagination.page,
          perPage: pagination.perPage,
          onPageChange: pagination.setPage,
          onPerPageChange: pagination.setPerPage,
        }}
        mobileRow={(alias) => (
          <div className="flex items-start justify-between gap-3">
            <div className="flex min-w-0 flex-1 flex-col gap-1">
              <span className="flex flex-wrap items-center gap-2">
                <span className={alias.name === null ? "text-muted-foreground" : "font-medium"}>
                  {alias.name ?? `Código ${alias.external_id}`}
                </span>
                <Badge variant="outline">{PARTNER_TYPE_LABELS[alias.partner_type]}</Badge>
              </span>
              <span className="text-sm text-muted-foreground">
                {[alias.name === null ? null : `código ${alias.external_id}`, alias.scale_name]
                  .filter(Boolean)
                  .join(" · ")}
              </span>
              {linkCell(alias, true)}
            </div>
            <ActionsMenu label={codeMenuLabel(participantCodeOf(alias))} entries={entriesFor(alias)} />
          </div>
        )}
      />
      {action?.mode === "link" ? (
        <LinkAliasDialog
          code={action.code}
          open={open}
          onOpenChange={setOpen}
          onLinked={() => setLeftList(filters.vinculado === "false")}
          onCloseAutoFocus={(event) => {
            if (!leftList) return;
            event.preventDefault();
            focusPageHeading();
          }}
        />
      ) : null}
      {action?.mode === "unlink" ? (
        <UnlinkAliasDialog
          code={action.code}
          open={open}
          onOpenChange={setOpen}
          onUnlinked={() => setLeftList(true)}
          onCloseAutoFocus={(event) => {
            if (!leftList) return;
            event.preventDefault();
            focusPageHeading();
          }}
        />
      ) : null}
    </div>
  );
}

export function ParticipantAliasesPage() {
  const canRead = useCan("participant_alias:read");
  return canRead ? <ParticipantsList /> : <ForbiddenState />;
}
