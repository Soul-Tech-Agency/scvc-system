"use client";

import { useQuery } from "@tanstack/react-query";
import { UserRoundCog } from "lucide-react";
import { parseAsString } from "nuqs";
import { useId, useState } from "react";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { DataTable, createDataTableColumnHelper } from "@/components/shared/data-table";
import { EmptyState } from "@/components/shared/empty-state";
import { FilterBar } from "@/components/shared/filter-bar";
import { FilterField } from "@/components/shared/filter-field";
import { FilterSelect } from "@/components/shared/filter-select";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { Document, EmptyValue } from "@/components/shared/formatted-values";
import { PageHeader } from "@/components/shared/page-header";
import { PartnerCombobox } from "@/components/shared/partner-combobox";
import { useCan } from "@/lib/account/active-company-context";
import { normalizeSearch } from "@/lib/normalize-search";
import { notify } from "@/lib/notify";
import { useListFilters, usePaginationParams } from "@/lib/list-params";
import { usePageError } from "@/lib/page-hold";

import {
  partnerTaxProfileQueryOptions,
  usePartnerTaxProfiles,
  useUpdatePartnerTaxProfile,
  type PartnerTaxProfile,
} from "../api/partner-tax-profiles";
import { TAX_PROFILE_PAGE_SIZE, useTaxProfiles } from "../api/tax-profiles";
import { definedPartnersText } from "../lib/labels";
import { isForbidden } from "../lib/page-errors";
import { DefinedBadge } from "./fiscal-badges";
import { FiscalProfilesNav } from "./fiscal-section-nav";
import { FilteredEmpty, ListCount } from "./page-parts";
import { PartnerTaxProfileDialog, partnerName, savedAnnouncement } from "./partner-tax-profile-dialog";
import { RowActions, type RowAction } from "./row-actions";
import { TextLink } from "@/components/shared/text-link";

export const PARTNER_PROFILES_TEXTS = {
  title: "Perfil fiscal dos parceiros",
  description:
    "Por padrão, o sistema escolhe o perfil de cada parceiro pelo documento e pela inscrição estadual. Aqui estão os parceiros em que alguém escolheu outro perfil.",
  picker: "Ver ou mudar o perfil de um parceiro",
  caption: "Parceiros com perfil fiscal definido",
  exempt: "Isento",
  noRegistration: "Sem inscrição",
  noAutomatic: "Sem perfil automático",
  change: "Mudar perfil",
  restore: "Voltar ao perfil automático",
  openPartner: "Abrir parceiro",
  history: "Ver histórico",
  restoreTitle: "Voltar ao perfil automático?",
  restoreConfirm: "Voltar ao automático",
  restored: "Perfil automático restaurado.",
  emptyTitle: "Nenhum parceiro com perfil definido",
  emptyText:
    "O sistema escolhe o perfil de cada parceiro pelo documento e pela inscrição estadual. Se um parceiro precisa de outro perfil, como uma cooperativa, escolha o parceiro acima e defina o perfil dele.",
  filteredText: "Nenhum parceiro tem este perfil definido.",
} as const;

const filters = { perfil: parseAsString };

export function restoreText(profile: PartnerTaxProfile): string {
  const start = `O sistema volta a escolher o perfil de ${partnerName(profile)} pelo documento e pela inscrição estadual.`;
  return profile.derived_profile_id
    ? `${start} Hoje isso dá ${profile.derived_profile_name ?? ""}.`
    : `${start} Hoje ele ficaria sem perfil, e as notas dele pediriam a correção da inscrição estadual.`;
}

function StateRegistration({ value }: { value: string | null }) {
  if (!value) return <span className="text-muted-foreground">{PARTNER_PROFILES_TEXTS.noRegistration}</span>;
  if (value.toUpperCase() === "ISENTO") return <span>{PARTNER_PROFILES_TEXTS.exempt}</span>;
  return <span className="tabular-nums">{value}</span>;
}

function DerivedProfile({ profile }: { profile: PartnerTaxProfile }) {
  return profile.derived_profile_id ? (
    <span>{profile.derived_profile_name}</span>
  ) : (
    <span className="text-muted-foreground">{PARTNER_PROFILES_TEXTS.noAutomatic}</span>
  );
}

function sortedByName(rows: readonly PartnerTaxProfile[]): PartnerTaxProfile[] {
  return [...rows].sort((a, b) =>
    normalizeSearch(partnerName(a)).localeCompare(normalizeSearch(partnerName(b)), "pt-BR"),
  );
}

function PartnerTaxProfilesList() {
  const pickerId = useId();
  const canUpdate = useCan("partner_tax_profile:update");
  const canReadPartners = useCan("partner:read");
  const canReadProfiles = useCan("tax_profile:read");
  const canSeeHistory = useCan("change_record:read");
  const pagination = usePaginationParams();
  const { filters: values, setFilters, clearFilters, isFiltered } = useListFilters(filters);
  const list = usePartnerTaxProfiles({
    page: pagination.page,
    per_page: TAX_PROFILE_PAGE_SIZE,
    ...(values.perfil ? { profile_id: values.perfil } : {}),
  });
  const listError = usePageError(list);
  const profiles = useTaxProfiles({ enabled: canReadProfiles });
  const update = useUpdatePartnerTaxProfile();
  const [pickedPartner, setPickedPartner] = useState<string | null>(null);
  const [editing, setEditing] = useState<PartnerTaxProfile | null>(null);
  const [dialogOpen, setDialogOpen] = useState(false);
  const [restoring, setRestoring] = useState<PartnerTaxProfile | null>(null);
  const [confirming, setConfirming] = useState(false);
  const [announcement, setAnnouncement] = useState("");
  const picked = useQuery({
    ...partnerTaxProfileQueryOptions(pickedPartner ?? ""),
    enabled: pickedPartner !== null,
    staleTime: 0,
  });

  if (isForbidden(listError)) return <ForbiddenState />;

  const openDialog = (profile: PartnerTaxProfile) => {
    setPickedPartner(null);
    setEditing(profile);
    setDialogOpen(true);
  };

  const actionsFor = (profile: PartnerTaxProfile): RowAction[] => [
    ...(canUpdate ? [{ label: PARTNER_PROFILES_TEXTS.change, onSelect: () => openDialog(profile), dialog: true }] : []),
    ...(canUpdate
      ? [
          {
            label: PARTNER_PROFILES_TEXTS.restore,
            dialog: true,
            onSelect: () => {
              setRestoring(profile);
              setConfirming(true);
            },
          },
        ]
      : []),
    ...(canReadPartners && profile.partner_name !== null
      ? [{ label: PARTNER_PROFILES_TEXTS.openPartner, href: `/parceiros/${profile.partner_id}` }]
      : []),
    ...(canSeeHistory
      ? [
          {
            label: PARTNER_PROFILES_TEXTS.history,
            href: `/auditoria/alteracoes?entidade=partner_tax_profile&registro=${profile.partner_id}`,
          },
        ]
      : []),
  ];

  const name = (profile: PartnerTaxProfile) =>
    canReadPartners && profile.partner_name !== null ? (
      <TextLink href={`/parceiros/${profile.partner_id}`}>{profile.partner_name}</TextLink>
    ) : (
      <span className="font-medium">{partnerName(profile)}</span>
    );

  const helper = createDataTableColumnHelper<PartnerTaxProfile>();
  const columns = helper.columns([
    helper.display({
      id: "partner",
      header: "Parceiro",
      meta: { className: "whitespace-normal wrap-anywhere" },
      cell: (info) => (
        <span className="flex flex-col">
          {name(info.row.original)}
          <Document value={info.row.original.partner_document} className="text-muted-foreground" />
        </span>
      ),
    }),
    helper.display({
      id: "registration",
      header: "Inscrição estadual",
      meta: { className: "max-lg:hidden" },
      cell: (info) => <StateRegistration value={info.row.original.state_registration} />,
    }),
    helper.display({
      id: "profile",
      header: "Perfil definido",
      meta: { className: "whitespace-normal" },
      cell: (info) => (
        <span className="flex flex-col items-start gap-1">
          <span className="wrap-anywhere">{info.row.original.profile_name ?? <EmptyValue />}</span>
          <DefinedBadge />
        </span>
      ),
    }),
    helper.display({
      id: "derived",
      header: "Sem a escolha",
      meta: { className: "whitespace-normal wrap-anywhere max-md:hidden" },
      cell: (info) => <DerivedProfile profile={info.row.original} />,
    }),
    helper.display({
      id: "actions",
      header: "Ações",
      meta: { align: "right", hiddenHeader: true },
      cell: (info) => (
        <RowActions label={`Ações de ${partnerName(info.row.original)}`} actions={actionsFor(info.row.original)} />
      ),
    }),
  ]);

  const total = list.data?.meta.total;
  const rows = list.data ? sortedByName(list.data.data) : undefined;
  const profileOptions = (profiles.data?.data ?? []).map((profile) => ({ value: profile.id, label: profile.name }));
  const dialogProfile = pickedPartner !== null ? (picked.data ?? null) : editing;

  return (
    <div className="flex flex-col">
      <PageHeader
        title={PARTNER_PROFILES_TEXTS.title}
        count={<ListCount text={total === undefined ? null : definedPartnersText(total)} />}
      />
      <FiscalProfilesNav />
      <p className="mb-6 max-w-prose text-muted-foreground">{PARTNER_PROFILES_TEXTS.description}</p>
      <div className="mb-6 flex max-w-xl flex-col gap-2">
        <label htmlFor={pickerId} className="text-sm font-medium">
          {PARTNER_PROFILES_TEXTS.picker}
        </label>
        <PartnerCombobox
          id={pickerId}
          value={pickedPartner}
          onChange={(partnerId) => {
            if (!partnerId) return;
            setEditing(null);
            setPickedPartner(partnerId);
            setDialogOpen(true);
          }}
        />
      </div>
      {canReadProfiles ? (
        <div className="mb-4">
          <FilterBar<{ perfil: string | null }>
            values={{ perfil: values.perfil }}
            onChange={(next) => setFilters({ perfil: next.perfil })}
            renderFilters={(current, change) => (
              <FilterField kind="select">
                <FilterSelect
                  label="Perfil"
                  value={current.perfil}
                  onChange={(perfil) => change({ perfil })}
                  options={profileOptions}
                />
              </FilterField>
            )}
            filterCount={1}
            activeCount={values.perfil ? 1 : 0}
            isFiltered={isFiltered}
            onClear={clearFilters}
          />
        </div>
      ) : null}
      <DataTable<PartnerTaxProfile>
        caption={PARTNER_PROFILES_TEXTS.caption}
        columns={columns}
        data={rows}
        total={total}
        getRowId={(profile) => profile.partner_id}
        isPending={list.isPending}
        isFetching={list.isFetching}
        error={list.error}
        onRetry={() => void list.refetch()}
        empty={
          isFiltered ? (
            <FilteredEmpty description={PARTNER_PROFILES_TEXTS.filteredText} onClear={clearFilters} />
          ) : (
            <EmptyState
              icon={UserRoundCog}
              title={PARTNER_PROFILES_TEXTS.emptyTitle}
              description={PARTNER_PROFILES_TEXTS.emptyText}
            />
          )
        }
        pagination={{
          page: pagination.page,
          perPage: TAX_PROFILE_PAGE_SIZE,
          onPageChange: pagination.setPage,
          onPerPageChange: () => undefined,
          pageSizes: [TAX_PROFILE_PAGE_SIZE],
        }}
        mobileRow={(profile) => (
          <div className="flex items-start justify-between gap-3">
            <div className="flex min-w-0 flex-col gap-1 text-sm">
              {name(profile)}
              <Document value={profile.partner_document} className="text-muted-foreground" />
              <span className="flex flex-wrap items-center gap-2">
                {`Perfil: ${profile.profile_name ?? ""}`}
                <DefinedBadge />
              </span>
              <span>
                Sem a escolha: <DerivedProfile profile={profile} />
              </span>
            </div>
            <RowActions label={`Ações de ${partnerName(profile)}`} actions={actionsFor(profile)} />
          </div>
        )}
      />
      <p role="status" className="sr-only">
        {announcement}
      </p>
      <PartnerTaxProfileDialog
        open={dialogOpen}
        onOpenChange={(open) => {
          setDialogOpen(open);
          if (!open) setPickedPartner(null);
        }}
        profile={dialogProfile}
        loading={pickedPartner !== null && picked.isPending}
        onSaved={(saved) => setAnnouncement(savedAnnouncement(saved))}
      />
      <ConfirmDialog
        open={confirming && restoring !== null}
        onOpenChange={setConfirming}
        variant="default"
        title={PARTNER_PROFILES_TEXTS.restoreTitle}
        description={restoring ? restoreText(restoring) : ""}
        confirmLabel={PARTNER_PROFILES_TEXTS.restoreConfirm}
        onConfirm={async () => {
          if (!restoring) return;
          const saved = await update.mutateAsync({ partnerId: restoring.partner_id, profileId: null });
          notify.success(PARTNER_PROFILES_TEXTS.restored);
          setAnnouncement(savedAnnouncement(saved));
        }}
      />
    </div>
  );
}

export function PartnerTaxProfilesPage() {
  const canRead = useCan("partner_tax_profile:read");
  return canRead ? <PartnerTaxProfilesList /> : <ForbiddenState />;
}
