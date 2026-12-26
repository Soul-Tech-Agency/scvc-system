"use client";

import { Plus } from "lucide-react";
import { useRouter } from "next/navigation";
import { useEffect, useState } from "react";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { DataTable, createDataTableColumnHelper } from "@/components/shared/data-table";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { LoadingState } from "@/components/shared/loading-state";
import { PageHeader } from "@/components/shared/page-header";
import { Button } from "@/components/ui/button";
import { useCan } from "@/lib/account/active-company-context";
import { focusPageHeading } from "@/lib/focus-page-heading";
import { usePaginationParams } from "@/lib/list-params";
import { notify } from "@/lib/notify";
import { usePageError } from "@/lib/page-hold";

import { TAX_PROFILE_PAGE_SIZE, useRemoveTaxProfile, useTaxProfiles, type TaxProfile } from "../api/tax-profiles";
import { profileCountText, profileRuleText } from "../lib/labels";
import { isForbidden } from "../lib/page-errors";
import { SystemBadge } from "./fiscal-badges";
import { FiscalProfilesNav, PARTNER_PROFILES_PATH } from "./fiscal-section-nav";
import { ListCount } from "./page-parts";
import { RowActions, type RowAction } from "./row-actions";
import { TaxProfileDialog } from "./tax-profile-dialog";
import { TextLink } from "@/components/shared/text-link";

export const TAX_PROFILES_TEXTS = {
  title: "Perfis fiscais de cliente",
  description:
    "O tipo de cliente decide qual regra fiscal a nota usa. Para um cliente com tributação especial, crie um perfil e escolha-o no parceiro.",
  create: "Novo perfil",
  caption: "Lista de perfis fiscais de cliente",
  rename: "Renomear",
  seeRules: "Ver regras deste perfil",
  seePartners: "Ver parceiros com este perfil",
  history: "Ver histórico",
  remove: "Remover",
  systemHint: "Usado pelo sistema.",
  removeText:
    "Ele sai da lista de perfis. Só é possível se nenhuma regra fiscal nem parceiro o usa. Esta ação não pode ser desfeita.",
  inUseHint: "Mude as regras e os parceiros que o usam e tente de novo.",
  removed: "Perfil removido.",
  rulesLink: "Ver as regras fiscais",
} as const;

function InUseHint({ profile }: { profile: TaxProfile | null }) {
  const canSeeRules = useCan("tax_rule:read");
  const canSeePartners = useCan("partner_tax_profile:read");
  if (!profile) return null;
  return (
    <span className="flex flex-col items-start gap-1">
      <span>{TAX_PROFILES_TEXTS.inUseHint}</span>
      {canSeeRules ? <TextLink href={`/fiscal/regras?perfil=${profile.id}`}>{TAX_PROFILES_TEXTS.seeRules}</TextLink> : null}
      {canSeePartners ? (
        <TextLink href={`${PARTNER_PROFILES_PATH}?perfil=${profile.id}`}>{TAX_PROFILES_TEXTS.seePartners}</TextLink>
      ) : null}
    </span>
  );
}

function ProfileName({ profile }: { profile: TaxProfile }) {
  return (
    <span className="flex flex-wrap items-center gap-2">
      <span className="font-medium">{profile.name}</span>
      {profile.system_key ? <SystemBadge /> : null}
    </span>
  );
}

function TaxProfilesList() {
  const canCreate = useCan("tax_profile:create");
  const canUpdate = useCan("tax_profile:update");
  const canDelete = useCan("tax_profile:delete");
  const canSeeRules = useCan("tax_rule:read");
  const canSeePartners = useCan("partner_tax_profile:read");
  const canSeeHistory = useCan("change_record:read");
  const pagination = usePaginationParams();
  const profiles = useTaxProfiles({ page: pagination.page });
  const profilesError = usePageError(profiles);
  const remove = useRemoveTaxProfile();
  const [editing, setEditing] = useState<TaxProfile | null>(null);
  const [dialogOpen, setDialogOpen] = useState(false);
  const [removing, setRemoving] = useState<TaxProfile | null>(null);
  const [confirming, setConfirming] = useState(false);
  const [removed, setRemoved] = useState(false);

  if (isForbidden(profilesError)) return <ForbiddenState />;

  const openDialog = (profile: TaxProfile | null) => {
    setEditing(profile);
    setDialogOpen(true);
  };

  const actionsFor = (profile: TaxProfile): RowAction[] => [
    ...(canUpdate ? [{ label: TAX_PROFILES_TEXTS.rename, onSelect: () => openDialog(profile), dialog: true }] : []),
    ...(canSeeRules ? [{ label: TAX_PROFILES_TEXTS.seeRules, href: `/fiscal/regras?perfil=${profile.id}` }] : []),
    ...(canSeePartners
      ? [{ label: TAX_PROFILES_TEXTS.seePartners, href: `${PARTNER_PROFILES_PATH}?perfil=${profile.id}` }]
      : []),
    ...(canSeeHistory
      ? [{ label: TAX_PROFILES_TEXTS.history, href: `/auditoria/alteracoes?entidade=tax_profile&registro=${profile.id}` }]
      : []),
    ...(canDelete
      ? [
          {
            label: TAX_PROFILES_TEXTS.remove,
            destructive: true as const,
            disabled: profile.system_key !== null,
            hint: profile.system_key !== null ? TAX_PROFILES_TEXTS.systemHint : undefined,
            onSelect: () => {
              setRemoved(false);
              setRemoving(profile);
              setConfirming(true);
            },
          },
        ]
      : []),
  ];

  const helper = createDataTableColumnHelper<TaxProfile>();
  const columns = helper.columns([
    helper.display({ id: "name", header: "Nome", cell: (info) => <ProfileName profile={info.row.original} /> }),
    helper.display({
      id: "rule",
      header: "Como é escolhido",
      meta: { className: "whitespace-normal text-muted-foreground" },
      cell: (info) => profileRuleText(info.row.original.system_key),
    }),
    helper.display({
      id: "actions",
      header: "Ações",
      meta: { align: "right", hiddenHeader: true },
      cell: (info) => (
        <RowActions label={`Ações do perfil ${info.row.original.name}`} actions={actionsFor(info.row.original)} />
      ),
    }),
  ]);

  const total = profiles.data?.meta.total;

  return (
    <div className="flex flex-col">
      <PageHeader
        title={TAX_PROFILES_TEXTS.title}
        count={<ListCount text={total === undefined ? null : profileCountText(total)} />}
        primaryAction={
          canCreate ? (
            <Button type="button" onClick={() => openDialog(null)}>
              <Plus aria-hidden="true" data-icon="inline-start" />
              {TAX_PROFILES_TEXTS.create}
            </Button>
          ) : null
        }
      />
      <FiscalProfilesNav />
      <p className="mb-4 max-w-prose text-muted-foreground">{TAX_PROFILES_TEXTS.description}</p>
      {profiles.isPending ? (
        <LoadingState rows={4} mobileRows={3} />
      ) : (
        <DataTable<TaxProfile>
          caption={TAX_PROFILES_TEXTS.caption}
          columns={columns}
          data={profiles.data?.data}
          total={total}
          getRowId={(profile) => profile.id}
          isPending={false}
          isFetching={profiles.isFetching}
          error={profiles.error}
          onRetry={() => void profiles.refetch()}
          empty={null}
          pagination={{
            page: pagination.page,
            perPage: TAX_PROFILE_PAGE_SIZE,
            onPageChange: pagination.setPage,
            onPerPageChange: () => undefined,
            pageSizes: [TAX_PROFILE_PAGE_SIZE],
          }}
          mobileRow={(profile) => (
            <div className="flex items-start justify-between gap-3">
              <div className="flex min-w-0 flex-col gap-1">
                <ProfileName profile={profile} />
                <span className="text-sm text-muted-foreground">{profileRuleText(profile.system_key)}</span>
              </div>
              <RowActions label={`Ações do perfil ${profile.name}`} actions={actionsFor(profile)} />
            </div>
          )}
        />
      )}
      {canSeeRules ? (
        <TextLink href="/fiscal/regras" className="mt-4 self-start max-md:py-3">
          {TAX_PROFILES_TEXTS.rulesLink}
        </TextLink>
      ) : null}
      <TaxProfileDialog open={dialogOpen} onOpenChange={setDialogOpen} profile={editing} />
      <ConfirmDialog
        open={confirming && removing !== null}
        onOpenChange={setConfirming}
        title={`Remover o perfil ${removing?.name ?? ""}?`}
        description={TAX_PROFILES_TEXTS.removeText}
        confirmLabel="Remover"
        pendingLabel="Removendo…"
        codes={["tax_profile_in_use", "system_tax_profile"]}
        codeHints={{ tax_profile_in_use: <InUseHint profile={removing} /> }}
        onConfirm={async () => {
          if (!removing) return;
          await remove.mutateAsync(removing.id);
          notify.success(TAX_PROFILES_TEXTS.removed);
          setRemoved(true);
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

function RedirectToPartners() {
  const router = useRouter();
  useEffect(() => {
    router.replace(PARTNER_PROFILES_PATH);
  }, [router]);
  return <LoadingState rows={4} mobileRows={3} />;
}

export function TaxProfilesPage() {
  const canRead = useCan("tax_profile:read");
  const canReadPartners = useCan("partner_tax_profile:read");
  if (canRead) return <TaxProfilesList />;
  if (canReadPartners) return <RedirectToPartners />;
  return <ForbiddenState />;
}
