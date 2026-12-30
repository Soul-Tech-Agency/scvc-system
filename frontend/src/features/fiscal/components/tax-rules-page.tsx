"use client";

import { AlertCircle, Plus, TriangleAlert, X } from "lucide-react";
import Link from "next/link";
import { parseAsString, parseAsStringLiteral } from "nuqs";
import { useRef, useState, type ReactNode, type RefObject } from "react";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { DataTable, createDataTableColumnHelper } from "@/components/shared/data-table";
import { ErrorAlert } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { Ncm } from "@/components/shared/formatted-values";
import { PageHeader } from "@/components/shared/page-header";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import { useCan } from "@/lib/account/active-company-context";
import { errorMessage } from "@/lib/api/api-error";
import { focusPageHeading } from "@/lib/focus-page-heading";
import { useListFilters } from "@/lib/list-params";
import { useMediaQuery } from "@/lib/use-media-query";
import { notify } from "@/lib/notify";

import { TAX_RULE_PAGE_SIZE, useRemoveTaxRule, useTaxRules, type TaxRule } from "../api/tax-rules";
import { useTaxProfiles, type TaxProfile } from "../api/tax-profiles";
import { DESTINATIONS, DESTINATION_LABELS, REMOVED_PROFILE_LABEL, asDestination, type Destination } from "../lib/labels";
import { isForbidden, isNotFound } from "../lib/page-errors";
import { FISCAL_OPERATION_LABELS } from "../schemas/tax-rule-schema";
import { SystemBadge } from "./fiscal-badges";
import { InfoNotice } from "./page-parts";
import { RowActions, type RowAction } from "./row-actions";
import { TextLink } from "@/components/shared/text-link";

export const TAX_RULES_TEXTS = {
  title: "Regras fiscais",
  description:
    "Cada nota usa a regra do tipo de cliente e do destino da venda. Preencha com o seu contador: o sistema não sugere valores.",
  create: "Nova regra",
  complete: "Todas as combinações têm regra",
  caption: "Regras fiscais da venda, por tipo de cliente e destino",
  customer: "Tipo de cliente",
  missingTaxes: "Faltam os tributos. Abra a regra para preencher.",
  noRule: "Sem regra",
  register: "Cadastrar regra",
  emptyTitle: "Nenhuma regra fiscal ainda",
  emptyText: "Preencha as regras com o seu contador. Elas decidem o CFOP e os impostos de cada nota.",
  ncmTitle: "Regras por NCM",
  ncmDescription: "Valem só para o produto com aquele NCM, no lugar da regra geral da mesma combinação.",
  ncmEmpty: "Nenhuma regra por NCM. Use quando o seu contador disser que uma cultura tem tributação diferente.",
  ncmCaption: "Regras por NCM",
  noProfiles: "Você não tem permissão para ver os perfis de cliente, então a grade não pode mostrar o que falta.",
  edit: "Editar",
  see: "Ver",
  history: "Ver histórico",
  remove: "Remover",
  removeText:
    "As próximas notas não usam mais esta regra, e as vendas para este tipo de cliente ficam sem regra até você cadastrar outra. As notas já emitidas não mudam.",
  removed: "Regra removida.",
  manageProfiles: "Perfis de cliente: gerenciar",
} as const;

const OPERATION = "sale";

const filters = {
  perfil: parseAsString,
  destino: parseAsStringLiteral(DESTINATIONS),
};

export function countText(filled: number, total: number): string {
  return filled === total ? TAX_RULES_TEXTS.complete : `${filled} de ${total} combinações têm regra`;
}

export function missingText(missing: number): string {
  return missing === 1
    ? "Falta a regra para 1 combinação. Uma venda para ela não recebe nota fiscal."
    : `Faltam regras para ${missing} combinações. Uma venda para elas não recebe nota fiscal.`;
}

function newRuleHref(profileId: string, destination: Destination): string {
  return `/fiscal/regras/nova?operacao=${OPERATION}&perfil=${profileId}&destino=${destination}`;
}

function generalRule(rules: readonly TaxRule[], profileId: string, destination: Destination): TaxRule | null {
  return rules.find((rule) => rule.profile_id === profileId && rule.destination === destination && rule.ncm === null) ?? null;
}

function ncmCount(rules: readonly TaxRule[], profileId: string, destination: Destination): number {
  return rules.filter((rule) => rule.profile_id === profileId && rule.destination === destination && rule.ncm !== null)
    .length;
}

function useRuleActions(onRemove: (rule: TaxRule) => void) {
  const canUpdate = useCan("tax_rule:update");
  const canDelete = useCan("tax_rule:delete");
  const canSeeHistory = useCan("change_record:read");
  return (rule: TaxRule): RowAction[] => [
    { label: canUpdate ? TAX_RULES_TEXTS.edit : TAX_RULES_TEXTS.see, href: `/fiscal/regras/${rule.id}` },
    ...(canSeeHistory
      ? [{ label: TAX_RULES_TEXTS.history, href: `/auditoria/alteracoes?entidade=tax_rule&registro=${rule.id}` }]
      : []),
    ...(canDelete ? [{ label: TAX_RULES_TEXTS.remove, destructive: true as const, onSelect: () => onRemove(rule) }] : []),
  ];
}

function GridSkeleton() {
  return (
    <div role="status" aria-busy="true" className="flex flex-col gap-2">
      <span className="sr-only">Carregando…</span>
      {Array.from({ length: 3 }, (_, index) => (
        <div key={index} className="grid gap-2 md:grid-cols-[14rem_1fr_1fr]">
          <Skeleton className="h-16" />
          <Skeleton className="h-16" />
          <Skeleton className="h-16" />
        </div>
      ))}
      <Skeleton className="mt-6 h-32" />
    </div>
  );
}

type CellProps = {
  rules: readonly TaxRule[];
  profile: TaxProfile;
  destination: Destination;
  canCreate: boolean;
  actionsFor: (rule: TaxRule) => RowAction[];
  onShowNcm: (profileId: string, destination: Destination) => void;
};

function MissingTaxes({ rule }: { rule: TaxRule }) {
  if (!rule.current_version?.pending_taxes.length) return null;
  return (
    <span className="flex items-start gap-1.5 text-sm text-warning">
      <AlertCircle aria-hidden="true" className="mt-0.5 size-4 shrink-0" />
      {TAX_RULES_TEXTS.missingTaxes}
    </span>
  );
}

function RuleCell({ rules, profile, destination, canCreate, actionsFor, onShowNcm }: CellProps) {
  const rule = generalRule(rules, profile.id, destination);
  const exceptions = ncmCount(rules, profile.id, destination);
  if (!rule) {
    return (
      <div className="flex flex-col items-start gap-2">
        <span className="flex items-center gap-1.5 text-warning">
          <AlertCircle aria-hidden="true" className="size-4 shrink-0" />
          {TAX_RULES_TEXTS.noRule}
        </span>
        {exceptions > 0 ? (
          <Button type="button" variant="link" className="h-auto p-0" onClick={() => onShowNcm(profile.id, destination)}>
            {`${exceptions} por NCM`}
          </Button>
        ) : null}
        {canCreate ? (
          <Button asChild variant="outline" size="sm" className="max-md:h-11 max-md:w-full">
            <Link
              href={newRuleHref(profile.id, destination)}
              aria-label={`${TAX_RULES_TEXTS.register} para ${profile.name}, ${DESTINATION_LABELS[destination].toLowerCase()}`}
            >
              {TAX_RULES_TEXTS.register}
            </Link>
          </Button>
        ) : null}
      </div>
    );
  }
  return (
    <div className="flex items-start justify-between gap-2">
      <div className="flex min-w-0 flex-col items-start gap-1">
        <TextLink href={`/fiscal/regras/${rule.id}`} className="wrap-anywhere">
          {rule.name}
        </TextLink>
        <span className="text-muted-foreground tabular-nums">
          {`CFOP ${rule.cfop}`}
          {exceptions > 0 ? (
            <>
              {" · "}
              <Button
                type="button"
                variant="link"
                className="h-auto p-0 align-baseline max-md:min-h-11"
                onClick={() => onShowNcm(profile.id, destination)}
              >
                {`${exceptions} por NCM`}
              </Button>
            </>
          ) : null}
        </span>
        <MissingTaxes rule={rule} />
      </div>
      <RowActions label={`Ações da regra ${rule.name}`} actions={actionsFor(rule)} />
    </div>
  );
}

function ProfileHeader({ profile }: { profile: TaxProfile }) {
  return (
    <span className="flex flex-wrap items-center gap-2">
      <span className="font-medium">{profile.name}</span>
      {profile.system_key ? <SystemBadge /> : null}
    </span>
  );
}

function RulesGrid(props: Omit<CellProps, "profile" | "destination"> & { profiles: readonly TaxProfile[] }) {
  const isWide = useMediaQuery("(min-width: 768px)", true);
  const { profiles, ...cell } = props;
  if (!isWide) {
    return (
      <div className="flex flex-col gap-4">
        {profiles.map((profile) => (
          <section key={profile.id} aria-label={profile.name} className="flex flex-col gap-3 surface p-3">
            <h3 className="text-base">
              <ProfileHeader profile={profile} />
            </h3>
            {DESTINATIONS.map((destination) => (
              <div key={destination} className="flex flex-col gap-2 border-t pt-3">
                <span className="text-sm text-muted-foreground">{DESTINATION_LABELS[destination]}</span>
                <RuleCell {...cell} profile={profile} destination={destination} />
              </div>
            ))}
          </section>
        ))}
      </div>
    );
  }
  return (
    <div className="overflow-x-auto surface">
      <table className="w-full text-sm">
        <caption className="sr-only">{TAX_RULES_TEXTS.caption}</caption>
        <thead>
          <tr className="bg-muted text-left">
            <th scope="col" className="w-56 px-3 py-2 font-medium">
              {TAX_RULES_TEXTS.customer}
            </th>
            {DESTINATIONS.map((destination) => (
              <th key={destination} scope="col" className="px-3 py-2 font-medium">
                {DESTINATION_LABELS[destination]}
              </th>
            ))}
          </tr>
        </thead>
        <tbody>
          {profiles.map((profile) => (
            <tr key={profile.id} className="border-t align-top">
              <th scope="row" className="px-3 py-3 text-left font-normal">
                <ProfileHeader profile={profile} />
              </th>
              {DESTINATIONS.map((destination) => (
                <td key={destination} className="px-3 py-3">
                  <RuleCell {...cell} profile={profile} destination={destination} />
                </td>
              ))}
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}

function ChipButton({ label, onClear }: { label: string; onClear: () => void }) {
  return (
    <Button
      type="button"
      variant="secondary"
      size="sm"
      aria-label={`${label} (remover filtro)`}
      onClick={onClear}
      className="self-start max-md:h-11"
    >
      {label}
      <X aria-hidden="true" />
    </Button>
  );
}

function NcmRules({
  rules,
  all,
  canCreate,
  actionsFor,
  chip,
  headingRef,
}: {
  rules: readonly TaxRule[];
  all: boolean;
  canCreate: boolean;
  actionsFor: (rule: TaxRule) => RowAction[];
  chip: ReactNode;
  headingRef: RefObject<HTMLHeadingElement | null>;
}) {
  const helper = createDataTableColumnHelper<TaxRule>();
  const columns = helper.columns([
    helper.display({
      id: "name",
      header: "Nome",
      meta: { className: "whitespace-normal" },
      cell: (info) => (
        <span className="flex flex-col items-start gap-1">
          <TextLink href={`/fiscal/regras/${info.row.original.id}`}>{info.row.original.name}</TextLink>
          <MissingTaxes rule={info.row.original} />
        </span>
      ),
    }),
    helper.display({
      id: "profile",
      header: "Tipo de cliente",
      meta: { className: "whitespace-normal" },
      cell: (info) => info.row.original.profile_name ?? REMOVED_PROFILE_LABEL,
    }),
    helper.display({
      id: "destination",
      header: "Destino",
      cell: (info) => {
        const destination = asDestination(info.row.original.destination);
        return destination ? DESTINATION_LABELS[destination] : info.row.original.destination;
      },
    }),
    helper.display({ id: "ncm", header: "NCM", cell: (info) => <Ncm value={info.row.original.ncm} /> }),
    helper.display({
      id: "cfop",
      header: "CFOP",
      cell: (info) => <span className="tabular-nums">{info.row.original.cfop}</span>,
    }),
    helper.display({
      id: "actions",
      header: "Ações",
      meta: { align: "right", hiddenHeader: true },
      cell: (info) => <RowActions label={`Ações da regra ${info.row.original.name}`} actions={actionsFor(info.row.original)} />,
    }),
  ]);
  return (
    <section aria-labelledby="regras-por-ncm" className="flex flex-col gap-3">
      <h2 id="regras-por-ncm" ref={headingRef} tabIndex={-1} className="text-lg font-semibold tracking-tight outline-none">
        {all ? TAX_RULES_TEXTS.title : TAX_RULES_TEXTS.ncmTitle}
      </h2>
      {all ? null : <p className="max-w-prose text-muted-foreground">{TAX_RULES_TEXTS.ncmDescription}</p>}
      {chip}
      <DataTable<TaxRule>
        caption={all ? TAX_RULES_TEXTS.title : TAX_RULES_TEXTS.ncmCaption}
        columns={columns}
        data={rules}
        getRowId={(rule) => rule.id}
        isPending={false}
        empty={
          <div className="flex flex-col items-start gap-3 p-4">
            <p className="text-muted-foreground">{all ? TAX_RULES_TEXTS.emptyText : TAX_RULES_TEXTS.ncmEmpty}</p>
            {canCreate ? (
              <Button asChild variant="outline">
                <Link href="/fiscal/regras/nova">{TAX_RULES_TEXTS.create}</Link>
              </Button>
            ) : null}
          </div>
        }
        mobileRow={(rule) => (
          <div className="flex items-start justify-between gap-3">
            <div className="flex min-w-0 flex-col gap-1 text-sm">
              <TextLink href={`/fiscal/regras/${rule.id}`} className="self-start">
                {rule.name}
              </TextLink>
              <span className="text-muted-foreground">
                {rule.profile_name ?? REMOVED_PROFILE_LABEL}
                {" · "}
                {DESTINATION_LABELS[asDestination(rule.destination) ?? "in_state"]}
              </span>
              <span className="tabular-nums">
                <Ncm value={rule.ncm} />
                {` · CFOP ${rule.cfop}`}
              </span>
            </div>
            <RowActions label={`Ações da regra ${rule.name}`} actions={actionsFor(rule)} />
          </div>
        )}
      />
    </section>
  );
}

function TaxRulesView() {
  const canCreate = useCan("tax_rule:create");
  const canReadProfiles = useCan("tax_profile:read");
  const { filters: values, setFilters } = useListFilters(filters);
  const rules = useTaxRules({ operation: OPERATION, per_page: TAX_RULE_PAGE_SIZE });
  const profiles = useTaxProfiles({ enabled: canReadProfiles });
  const remove = useRemoveTaxRule();
  const ncmHeading = useRef<HTMLHeadingElement>(null);
  const [removing, setRemoving] = useState<TaxRule | null>(null);
  const [confirming, setConfirming] = useState(false);
  const [removed, setRemoved] = useState(false);
  const actionsFor = useRuleActions((rule) => {
    setRemoved(false);
    setRemoving(rule);
    setConfirming(true);
  });

  if (isForbidden(rules.error)) return <ForbiddenState />;

  const pending = rules.isPending || (canReadProfiles && profiles.isPending);
  const error = rules.error ?? (canReadProfiles ? profiles.error : null);
  const allRules = rules.data?.data ?? [];
  const profileRows = profiles.data?.data ?? [];
  const cells = profileRows.length * DESTINATIONS.length;
  const filled = profileRows.reduce(
    (sum, profile) => sum + DESTINATIONS.filter((destination) => generalRule(allRules, profile.id, destination)).length,
    0,
  );
  const missing = cells - filled;
  const showGrid = canReadProfiles && !pending && !error;
  const ncmRules = allRules.filter(
    (rule) =>
      rule.ncm !== null &&
      (!values.perfil || rule.profile_id === values.perfil) &&
      (!values.destino || rule.destination === values.destino),
  );
  const chipProfile = profileRows.find((profile) => profile.id === values.perfil);
  const chipParts = [chipProfile?.name ?? null, values.destino ? DESTINATION_LABELS[values.destino] : null].filter(Boolean);
  const chip =
    values.perfil || values.destino ? (
      <ChipButton
        label={`Só: ${chipParts.join(", ")}`}
        onClear={() => setFilters({ perfil: null, destino: null })}
      />
    ) : null;

  const showNcm = (profileId: string, destination: Destination) => {
    setFilters({ perfil: profileId, destino: destination });
    window.setTimeout(() => ncmHeading.current?.focus(), 0);
  };

  const count = showGrid ? countText(filled, cells) : null;

  return (
    <div className="flex flex-col gap-6">
      <PageHeader
        title={TAX_RULES_TEXTS.title}
        className="pb-0"
        count={count}
        description={TAX_RULES_TEXTS.description}
        primaryAction={
          canCreate ? (
            <Button asChild>
              <Link href="/fiscal/regras/nova">
                <Plus aria-hidden="true" data-icon="inline-start" />
                {TAX_RULES_TEXTS.create}
              </Link>
            </Button>
          ) : null
        }
      />
      {pending ? (
        <GridSkeleton />
      ) : error ? (
        <ErrorAlert
          message={errorMessage(error)}
          onRetry={() => {
            void rules.refetch();
            if (canReadProfiles) void profiles.refetch();
          }}
        />
      ) : (
        <>
          {showGrid && missing > 0 && allRules.length > 0 ? (
            <Alert variant="warning" role="status">
              <TriangleAlert aria-hidden="true" />
              <AlertDescription>{missingText(missing)}</AlertDescription>
            </Alert>
          ) : null}
          {!canReadProfiles ? <InfoNotice>{TAX_RULES_TEXTS.noProfiles}</InfoNotice> : null}
          {showGrid ? (
            <section aria-labelledby="grade-venda" className="flex flex-col gap-3">
              <h2 id="grade-venda" className="text-lg font-semibold tracking-tight">
                {FISCAL_OPERATION_LABELS.sale}
              </h2>
              {allRules.length === 0 ? (
                <div className="flex flex-col gap-1">
                  <p className="font-semibold">{TAX_RULES_TEXTS.emptyTitle}</p>
                  <p className="max-w-prose text-muted-foreground">{TAX_RULES_TEXTS.emptyText}</p>
                </div>
              ) : null}
              <RulesGrid
                profiles={profileRows}
                rules={allRules}
                canCreate={canCreate}
                actionsFor={actionsFor}
                onShowNcm={showNcm}
              />
            </section>
          ) : null}
          {!canReadProfiles ? (
            <NcmRules
              rules={allRules}
              all
              canCreate={canCreate}
              actionsFor={actionsFor}
              chip={null}
              headingRef={ncmHeading}
            />
          ) : ncmRules.length > 0 || canCreate || chip ? (
            <NcmRules
              rules={ncmRules}
              all={false}
              canCreate={canCreate}
              actionsFor={actionsFor}
              chip={chip}
              headingRef={ncmHeading}
            />
          ) : null}
          {canReadProfiles ? (
            <TextLink href="/fiscal/perfis" className="self-start max-md:py-3">
              {TAX_RULES_TEXTS.manageProfiles}
            </TextLink>
          ) : null}
        </>
      )}
      <ConfirmDialog
        open={confirming && removing !== null}
        onOpenChange={setConfirming}
        title={`Remover a regra ${removing?.name ?? ""}?`}
        description={TAX_RULES_TEXTS.removeText}
        confirmLabel="Remover"
        pendingLabel="Removendo…"
        onConfirm={async () => {
          if (!removing) return;
          await remove.mutateAsync(removing.id);
          notify.success(TAX_RULES_TEXTS.removed);
          setRemoved(true);
        }}
        onError={(failure) => {
          if (isNotFound(failure)) void rules.refetch();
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

export function TaxRulesPage() {
  const canRead = useCan("tax_rule:read");
  return canRead ? <TaxRulesView /> : <ForbiddenState />;
}
