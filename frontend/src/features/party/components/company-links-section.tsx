"use client";

import { Link2, TriangleAlert } from "lucide-react";
import { useRef, useState } from "react";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { DataTable, createDataTableColumnHelper } from "@/components/shared/data-table";
import { EmptyState } from "@/components/shared/empty-state";
import { ErrorAlert } from "@/components/shared/error-state";
import { LoadingState } from "@/components/shared/loading-state";
import { TextLink } from "@/components/shared/text-link";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import type { Company } from "@/lib/account/queries";
import { isApiError } from "@/lib/api/api-error";
import { formatDate } from "@/lib/formatters";
import { notify } from "@/lib/notify";

import { useCompanyLinks, useRemoveCompanyLink, type CompanyLink } from "../api/company-links";
import { FARM_SEES, LINK_FARM_LABEL, LinkFarmDialog } from "./link-farm-dialog";

export const COMPANY_LINKS_TEXTS = {
  merchantTitle: "Fazendas vinculadas",
  merchantIntro: [
    ...FARM_SEES,
    "Só vê quem também tem acesso a esta cerealista, e esse acesso mostra os dados de todos os produtores daqui.",
    "Quando a fazenda escolhe um ticket numa colheita, o número, o dia e os pesos ficam lá, para quem vê as colheitas dela.",
  ],
  farmTitle: "Cerealistas vinculadas",
  farmIntro: [
    "Esta fazenda vê o próprio grão nestas cerealistas: o saldo, os tickets de entrada e as saídas.",
    "Só vê quem também tem acesso à cerealista.",
    "Quem cria o vínculo é o dono da cerealista. Ele precisa ser membro desta fazenda, mesmo sem nenhuma permissão.",
  ],
  farm: "Fazenda",
  partner: "Cadastro na cerealista",
  merchant: "Cerealista",
  since: "Desde",
  actions: "Ações",
  remove: "Desfazer",
  removeConfirm: "Desfazer vínculo",
  removing: "Desfazendo…",
  removed: "Vínculo desfeito.",
  gone: "Este vínculo não existe mais.",
  partnerRemoved: "Cadastro removido",
  partnerRemovedText: "O cadastro da fazenda na cerealista foi removido.",
  loadError: "Não foi possível carregar os vínculos.",
  emptyMerchant: "Nenhuma fazenda vinculada.",
  emptyMerchantOwner:
    "Vincule a fazenda de um produtor ao cadastro dela aqui para ela ver o próprio grão: o saldo, os tickets de entrada e as saídas. Nada de outro produtor, nem comprador ou preço.",
  emptyMerchantMember: "Só o dono da cerealista vincula fazendas.",
  emptyFarm: "Nenhuma cerealista vinculada.",
  emptyFarmText:
    "Para ver o grão da fazenda numa cerealista (o saldo, os tickets de entrada e as saídas), peça ao dono dela para vincular esta fazenda.",
} as const;

const HEADING_ID = "vinculos";

export function removeLabel(name: string): string {
  return `Desfazer o vínculo com ${name}`;
}

export function removeTitle(name: string): string {
  return `${removeLabel(name)}?`;
}

export function removeDescription(onMerchant: boolean, name: string): string {
  const kept = "Os tickets já escolhidos em colheitas continuam na fazenda.";
  return onMerchant
    ? `A ${name} deixa de ver o saldo, os tickets e as saídas dela nesta cerealista. ${kept} Nada é apagado aqui, e o vínculo pode ser criado de novo.`
    : `Esta fazenda deixa de ver o saldo, os tickets e as saídas dela na ${name}. ${kept} Para vincular de novo, peça ao dono da cerealista.`;
}

function linkRowId(id: string): string {
  return `vinculo-${id}`;
}

function RemovedBadge() {
  return (
    <Badge variant="warning">
      <TriangleAlert aria-hidden="true" />
      {COMPANY_LINKS_TEXTS.partnerRemoved}
    </Badge>
  );
}

function RemovedLine() {
  return <span className="block text-sm text-muted-foreground">{COMPANY_LINKS_TEXTS.partnerRemovedText}</span>;
}

function PartnerCell({ link }: { link: CompanyLink }) {
  if (!link.partner) return null;
  if (link.partner_removed) {
    return (
      <span className="flex flex-col gap-1">
        <span className="flex flex-wrap items-center gap-2">
          <span className="text-muted-foreground">{link.partner.name}</span>
          <RemovedBadge />
        </span>
        <RemovedLine />
      </span>
    );
  }
  return <TextLink href={`/parceiros/${link.partner.id}`}>{link.partner.name}</TextLink>;
}

function MerchantCell({ link }: { link: CompanyLink }) {
  return (
    <span className="flex flex-col gap-1">
      <span className="flex flex-wrap items-center gap-2">
        <span className="font-medium">{link.grain_merchant.name}</span>
        {link.partner_removed ? <RemovedBadge /> : null}
      </span>
      {link.partner_removed ? <RemovedLine /> : null}
    </span>
  );
}

export function CompanyLinksSection({
  company,
  isOwner,
  canReadPartners,
}: {
  company: Company;
  isOwner: boolean;
  canReadPartners: boolean;
}) {
  const onMerchant = company.kind === "grain_merchant";
  const showPartner = onMerchant && canReadPartners;
  const canLink = onMerchant && isOwner;
  const query = useCompanyLinks(company.id);
  const remove = useRemoveCompanyLink(company.id);
  const heading = useRef<HTMLHeadingElement>(null);
  const removedRef = useRef(false);
  const [linking, setLinking] = useState(false);
  const [removing, setRemoving] = useState<CompanyLink | null>(null);
  const [confirming, setConfirming] = useState(false);

  const otherName = (link: CompanyLink) => (onMerchant ? link.farm.name : link.grain_merchant.name);
  const links = query.data?.data;
  const linkedFarmIds = new Set(links?.map((link) => link.farm.id));

  const removeButton = (link: CompanyLink, className?: string) =>
    isOwner ? (
      <Button
        type="button"
        variant="outline"
        size="sm"
        className={className}
        aria-label={removeLabel(otherName(link))}
        onClick={() => {
          setRemoving(link);
          setConfirming(true);
        }}
      >
        {COMPANY_LINKS_TEXTS.remove}
      </Button>
    ) : null;

  const nameCell = (link: CompanyLink) =>
    onMerchant ? (
      <span id={linkRowId(link.id)} tabIndex={-1} className="font-medium outline-none">
        {link.farm.name}
      </span>
    ) : (
      <MerchantCell link={link} />
    );

  const helper = createDataTableColumnHelper<CompanyLink>();
  const columns = helper.columns([
    helper.display({
      id: "name",
      header: onMerchant ? COMPANY_LINKS_TEXTS.farm : COMPANY_LINKS_TEXTS.merchant,
      meta: { className: "whitespace-normal" },
      cell: (info) => nameCell(info.row.original),
    }),
    ...(showPartner
      ? [
          helper.display({
            id: "partner",
            header: COMPANY_LINKS_TEXTS.partner,
            meta: { className: "whitespace-normal" },
            cell: (info) => <PartnerCell link={info.row.original} />,
          }),
        ]
      : []),
    helper.display({
      id: "since",
      header: COMPANY_LINKS_TEXTS.since,
      meta: { align: "right" },
      cell: (info) => formatDate(info.row.original.created_at),
    }),
    ...(isOwner
      ? [
          helper.display({
            id: "actions",
            header: COMPANY_LINKS_TEXTS.actions,
            meta: { align: "right", hiddenHeader: true },
            cell: (info) => removeButton(info.row.original),
          }),
        ]
      : []),
  ]);

  const title = onMerchant ? COMPANY_LINKS_TEXTS.merchantTitle : COMPANY_LINKS_TEXTS.farmTitle;
  const intro = onMerchant ? COMPANY_LINKS_TEXTS.merchantIntro : COMPANY_LINKS_TEXTS.farmIntro;
  const linkButton = (
    <Button type="button" className="max-sm:w-full" onClick={() => setLinking(true)}>
      {LINK_FARM_LABEL}
    </Button>
  );

  const empty = onMerchant ? (
    <EmptyState
      icon={Link2}
      headingLevel={3}
      title={COMPANY_LINKS_TEXTS.emptyMerchant}
      description={isOwner ? COMPANY_LINKS_TEXTS.emptyMerchantOwner : COMPANY_LINKS_TEXTS.emptyMerchantMember}
      action={canLink ? linkButton : undefined}
    />
  ) : (
    <EmptyState
      icon={Link2}
      headingLevel={3}
      title={COMPANY_LINKS_TEXTS.emptyFarm}
      description={COMPANY_LINKS_TEXTS.emptyFarmText}
    />
  );

  let body;
  if (query.isPending) {
    body = <LoadingState rows={3} mobileRows={3} />;
  } else if (query.isError) {
    body = <ErrorAlert message={COMPANY_LINKS_TEXTS.loadError} onRetry={() => void query.refetch()} />;
  } else {
    body = (
      <DataTable<CompanyLink>
        caption={title}
        columns={columns}
        data={links}
        getRowId={(link) => link.id}
        isPending={false}
        isFetching={query.isFetching}
        empty={empty}
        mobileRow={(link) => (
          <div className="flex flex-col gap-1">
            {nameCell(link)}
            {showPartner && link.partner ? (
              <span className="text-sm">
                Cadastro: <PartnerCell link={link} />
              </span>
            ) : null}
            <span className="text-sm text-muted-foreground tabular-nums">
              {COMPANY_LINKS_TEXTS.since} {formatDate(link.created_at)}
            </span>
            {removeButton(link, "mt-2 h-11 w-full")}
          </div>
        )}
      />
    );
  }

  return (
    <section aria-labelledby={HEADING_ID} className="flex flex-col gap-4">
      <div className="flex flex-wrap items-start justify-between gap-3">
        <h2 id={HEADING_ID} ref={heading} tabIndex={-1} className="text-lg font-semibold outline-none">
          {title}
        </h2>
        {canLink && links?.length !== 0 ? linkButton : null}
      </div>
      <div className="text-sm text-muted-foreground">
        {intro.map((line) => (
          <p key={line}>{line}</p>
        ))}
      </div>
      {body}
      {canLink ? (
        <LinkFarmDialog
          key={company.id}
          companyId={company.id}
          linkedFarmIds={linkedFarmIds}
          open={linking}
          onOpenChange={setLinking}
          onLinked={(linkId) => document.getElementById(linkRowId(linkId))?.focus()}
        />
      ) : null}
      <ConfirmDialog
        open={confirming}
        onOpenChange={setConfirming}
        title={removing ? removeTitle(otherName(removing)) : ""}
        description={removing ? removeDescription(onMerchant, otherName(removing)) : ""}
        confirmLabel={COMPANY_LINKS_TEXTS.removeConfirm}
        pendingLabel={COMPANY_LINKS_TEXTS.removing}
        onCloseAutoFocus={(event) => {
          if (!removedRef.current) return;
          removedRef.current = false;
          event.preventDefault();
          heading.current?.focus();
        }}
        onConfirm={async () => {
          if (!removing) return;
          try {
            await remove.mutateAsync(removing.id);
            notify.success(COMPANY_LINKS_TEXTS.removed);
          } catch (error) {
            if (!isApiError(error) || error.status !== 404) throw error;
            notify.error(COMPANY_LINKS_TEXTS.gone);
          }
          removedRef.current = true;
        }}
      />
    </section>
  );
}
