"use client";

import { useQueryClient } from "@tanstack/react-query";
import { Info, Link2, MoreHorizontal, Receipt, TriangleAlert } from "lucide-react";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { parseAsInteger, useQueryState } from "nuqs";
import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";

import { DataTable, createDataTableColumnHelper } from "@/components/shared/data-table";
import { DocumentTitle } from "@/components/shared/document-title";
import { EmptyState } from "@/components/shared/empty-state";
import { ErrorAlert } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { DateTime, Money, Quantity } from "@/components/shared/formatted-values";
import { GrainMerchantOnly } from "@/components/shared/grain-merchant-only";
import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { NotFoundState } from "@/components/shared/not-found-state";
import { PageBreadcrumb } from "@/components/shared/page-breadcrumb";
import { PageHeader } from "@/components/shared/page-header";
import { TextLink } from "@/components/shared/text-link";
import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import { useCan, useIsOwner } from "@/lib/account/active-company-context";
import { errorMessage } from "@/lib/api/api-error";
import { focusPageHeading } from "@/lib/focus-page-heading";
import { formatCalendarDate, formatCount, formatDate } from "@/lib/formatters";
import { notify } from "@/lib/notify";
import { usePageError } from "@/lib/page-hold";
import { todayInBrasilia } from "@/lib/period";

import { BlocksSkeleton, TitleSkeleton } from "../../components/detail-parts";
import { RowActions, type RowAction } from "../../components/row-actions";
import { SignedBadgeLink } from "../../components/signed-badge";
import { SignedCopiesSection } from "../../components/signed-copies-section";
import { historyPath } from "../../lib/paths";
import { isForbidden, isNotFound } from "../../lib/page-errors";
import { useSettlementAdvice } from "../../lib/settlement-advice";
import { serviceSignedCopies } from "../api/attachments";
import {
  LINKS_PAGE_SIZE,
  refreshContract,
  useContractStatements,
  useServiceContract,
  useTicketLinks,
  useUnlinkTicket,
} from "../api/service-contracts";
import type { ServiceContract, ServiceStatement, ServiceTicketLink } from "../api/types";
import {
  SERVICE_CONTRACTS_PATH,
  basisLabel,
  clientOf,
  fullName,
  hasDrying,
  hasPointLine,
  isNotBillable,
  kilos,
  lineText,
  moistureOf,
  newStatementPath,
  paymentSentence,
  paymentTermsOf,
  periodText,
  productLine,
  receivablePath,
  sacks,
  serviceContractEditPath,
  statementPath,
  suggestionsPath,
  ticketPath,
} from "../lib/names";
import {
  BilledBadge,
  ChangedAfterBillingBadge,
  ServiceBadge,
  ServiceStatusBadge,
  StatementStatusBadge,
  UnbilledBadge,
  useBillAgainText,
} from "./service-badges";
import {
  CloseServiceContractDialog,
  RemoveServiceContractDialog,
  ReopenServiceContractDialog,
  SERVICE_DIALOG_TEXTS,
} from "./service-contract-dialogs";
import { ServiceNumberDialog } from "./service-contract-edit-dialogs";
import { STATEMENT_TEXTS, hasSettlements } from "./statement-page";
import { ReverseStatementDialog, ticketCount } from "./statement-reverse-dialog";
import { KilosOverSacks, MoistureCell, NotBillableMark, TicketCode, TitleSituation } from "./ticket-parts";
import { CHARGES_SECTION_ID, ShortfallChargesSection, WaiverBalanceSection } from "./waiver-sections";
import { ENCONTRO_PART_LABEL } from "../../lib/encontro-texts";

export const SERVICE_PAGE_TEXTS = {
  listCrumb: "Contratos de serviço",
  bill: "Gerar medição",
  suggest: "Sugerir tickets",
  edit: "Editar",
  more: "Mais ações",
  close: "Encerrar contrato",
  reopen: "Reabrir contrato",
  history: "Ver histórico",
  remove: "Remover",
  removeBlocked: "Tem tickets ou medições.",
  about: "O contrato",
  progress: "Andamento",
  tickets: "Tickets vinculados",
  ticketsLine:
    "Cobrar não muda o ticket, o estoque nem o saldo do cliente: o cliente fica com o que o ticket lançou, o peso final depois dos descontos da balança.",
  statements: "Medições",
  noStatementPermission: "Você não tem permissão para ver as medições.",
  changeNumber: "Mudar o número",
  periodPassed: "O período do contrato passou.",
  truncated: "Só os primeiros 1.000 tickets cobrados foram conferidos.",
  flaggedText: "A medição já feita não muda sozinha.",
  seeStatement: "Ver medição",
  seeTicket: "Ver ticket",
  unlink: "Desvincular",
  unlinkBlocked: "Já foi cobrado.",
  unlinkText:
    "Ele sai deste contrato e deixa de poder ser cobrado nele. O ticket, o estoque e o saldo do cliente não mudam.",
  unlinkPending: "Desvinculando…",
  unlinked: "Ticket desvinculado.",
  removedTicket: "Ticket removido",
  noTicketsTitle: "Nenhum ticket vinculado",
  noTicketsClosed: "Este contrato foi encerrado sem tickets vinculados.",
  noStatementsTitle: "Nenhuma medição",
  noStatementsText: "Cada medição cobra os tickets que você escolher e cria uma conta a receber do cliente.",
  linkFirst: "Vincule tickets primeiro.",
  seeTitle: "Ver a conta a receber",
  reverse: "Estornar medição",
  seeHistory: "Ver o histórico deste contrato",
};

export function closedNotice(closedAt: string | null): string {
  return `Este contrato foi encerrado em ${formatDate(closedAt)}. Ele não recebe mais tickets nem medições. As medições já feitas continuam aqui e podem ser estornadas. Para cobrar de novo, o dono precisa reabrir o contrato.`;
}

export function flaggedTitle(count: number): string {
  return count === 1 ? "1 ticket alterado depois da medição" : `${formatCount(count)} tickets alterados depois da medição`;
}

function noTicketsText(product: string | null): string {
  return `Os tickets do cliente entram no contrato quando você os vincula. O sistema sugere os de ${product ?? "produto"} do período, e você confirma.`;
}

export function unlinkedWithCharge(grams: number): string {
  return `Ticket desvinculado. Cobrança pendente de ${sacks(grams)} criada.`;
}

export function unlinkWaiverText(remaining: number, ticket: number): { warning: boolean; text: string } {
  const after = remaining - ticket;
  if (after >= 0) return { warning: false, text: `O saldo de isenção fica em ${sacks(after)}.` };
  const head = `O saldo de isenção ficará negativo em ${sacks(-after)}.`;
  if (remaining < 0) {
    const fresh = Math.min(ticket, -after);
    return {
      warning: true,
      text: `${head} Será criada uma cobrança pendente da taxa de secagem e limpeza sobre a parte nova, ${sacks(fresh)}, para o financeiro aprovar ou dispensar.`,
    };
  }
  return {
    warning: true,
    text: `${head} Será criada uma cobrança pendente da taxa de secagem e limpeza sobre essa diferença, para o financeiro aprovar ou dispensar.`,
  };
}

function UnlinkWaiverNote({ contract, link }: { contract: ServiceContract; link: ServiceTicketLink }) {
  const balance = contract.waiver_balance;
  const ticket = link.ticket?.final_weight_grams ?? 0;
  if (!balance) return null;
  const note = unlinkWaiverText(balance.remaining_quantity, ticket);
  if (!note.warning) return <span>{note.text}</span>;
  return (
    <span className="flex items-start gap-2 rounded-lg border border-warning bg-warning-soft px-3 py-2 text-warning">
      <TriangleAlert aria-hidden="true" className="mt-0.5 size-4 shrink-0" />
      <span>{note.text}</span>
    </span>
  );
}

function SectionHeading({ id, children }: { id: string; children: ReactNode }) {
  return (
    <h2 id={id} tabIndex={-1} className="text-lg font-semibold focus-visible:outline-none">
      {children}
    </h2>
  );
}

function ProgressBar({ progress }: { progress: string | null }) {
  const ratio = Math.min(1, Math.max(0, Number(progress ?? "0")));
  return (
    <span aria-hidden="true" className="block h-1.5 w-40 overflow-hidden rounded-full bg-muted">
      <span className="block h-full rounded-full bg-primary" style={{ width: `${Math.round(ratio * 100)}%` }} />
    </span>
  );
}

function percentOf(progress: string | null): number {
  return Math.round(Number(progress ?? "0") * 100);
}

function Notices({ contract }: { contract: ServiceContract }) {
  const isOwner = useIsOwner();
  const flagged = contract.flagged_tickets ?? [];
  const billAgain = useBillAgainText();
  const [reopening, setReopening] = useState(false);
  const queryClient = useQueryClient();
  return (
    <div className="flex flex-col gap-3">
      {contract.status === "closed" ? (
        <Alert variant="info" role="status">
          <Info aria-hidden="true" />
          <AlertDescription className="flex flex-col items-start gap-3">
            <p>{closedNotice(contract.closed_at)}</p>
            {isOwner ? (
              <Button type="button" variant="outline" onClick={() => setReopening(true)}>
                {SERVICE_PAGE_TEXTS.reopen}
              </Button>
            ) : null}
          </AlertDescription>
        </Alert>
      ) : null}
      {flagged.length > 0 ? (
        <Alert variant="warning" role="status">
          <TriangleAlert aria-hidden="true" />
          <AlertTitle>{flaggedTitle(flagged.length)}</AlertTitle>
          <AlertDescription className="flex flex-col gap-2">
            <p>{`${billAgain} ${SERVICE_PAGE_TEXTS.flaggedText}`}</p>
            <ul className="flex flex-col gap-1">
              {flagged.slice(0, 5).map((each) => (
                <li key={each.ticket_id} className="flex flex-wrap items-center gap-2">
                  <span>{`Ticket ${each.scale_code}`}</span>
                  <TextLink href={statementPath(contract.id, each.statement_id)}>{SERVICE_PAGE_TEXTS.seeStatement}</TextLink>
                </li>
              ))}
            </ul>
            {flagged.length > 5 ? <p>{`e mais ${formatCount(flagged.length - 5)}`}</p> : null}
          </AlertDescription>
        </Alert>
      ) : null}
      {contract.flagged_truncated ? (
        <Alert variant="info" role="status">
          <Info aria-hidden="true" />
          <AlertDescription>{SERVICE_PAGE_TEXTS.truncated}</AlertDescription>
        </Alert>
      ) : null}
      <ReopenServiceContractDialog
        target={contract}
        open={reopening}
        onOpenChange={setReopening}
        onDone={() => undefined}
        onGone={() => void refreshContract(queryClient, contract.id)}
        onRefresh={() => void refreshContract(queryClient, contract.id)}
        onCloseAutoFocus={(event) => {
          event.preventDefault();
          focusPageHeading();
        }}
      />
    </div>
  );
}

function AboutSection({ contract, onNumber }: { contract: ServiceContract; onNumber: () => void }) {
  const canUpdate = useCan("service_contract:update");
  const canPartners = useCan("partner:read");
  const canProducts = useCan("product:read");
  const canHarvests = useCan("harvest:read");
  const [today] = useState(() => todayInBrasilia());
  return (
    <section aria-labelledby="o-contrato" className="flex flex-col gap-3">
      <SectionHeading id="o-contrato">{SERVICE_PAGE_TEXTS.about}</SectionHeading>
      <LabeledValueList>
        <LabeledValue
          label="Número"
          value={
            <span className="flex flex-wrap items-center gap-3">
              <span className="tabular-nums">{contract.number}</span>
              {canUpdate ? (
                <Button type="button" variant="outline" size="sm" onClick={onNumber}>
                  {SERVICE_PAGE_TEXTS.changeNumber}
                </Button>
              ) : null}
            </span>
          }
        />
        <LabeledValue
          label="Cliente"
          value={
            canPartners && contract.partner_name ? (
              <TextLink href={`/parceiros/${contract.partner_id}`}>{contract.partner_name}</TextLink>
            ) : (
              clientOf(contract)
            )
          }
        />
        <LabeledValue
          label="Produto · Safra"
          value={
            <span>
              {canProducts && contract.product_name ? (
                <TextLink href={`/estoque/produtos/${contract.product_id}`}>{contract.product_name}</TextLink>
              ) : (
                contract.product_name
              )}
              {" · "}
              {canHarvests && contract.harvest_name ? (
                <TextLink href={`/estoque/safras/${contract.harvest_id}`}>{contract.harvest_name}</TextLink>
              ) : (
                contract.harvest_name
              )}
            </span>
          }
        />
        <LabeledValue
          label="Período"
          value={
            <span className="flex flex-col">
              <span className="tabular-nums">{periodText(contract.delivery_from, contract.delivery_until)}</span>
              {contract.status === "open" && contract.delivery_until < today ? (
                <span className="text-sm text-muted-foreground">{SERVICE_PAGE_TEXTS.periodPassed}</span>
              ) : null}
            </span>
          }
        />
        <LabeledValue
          label="Serviços"
          value={
            <span className="flex flex-col">
              {contract.lines.map((line) => (
                <span key={line.service_type}>{lineText(line)}</span>
              ))}
            </span>
          }
        />
        <LabeledValue label="Peso cobrado" value={basisLabel(contract.billing_basis)} />
        <LabeledValue label="Pagamento" value={paymentSentence(paymentTermsOf(contract))} />
        <LabeledValue
          label="Estimativa"
          value={
            contract.estimated_quantity === null ? null : (
              <Quantity value={contract.estimated_quantity} unit="sc" also="kg" layout="inline" />
            )
          }
        />
        <LabeledValue label="Observações" value={contract.notes} />
      </LabeledValueList>
    </section>
  );
}

function ProgressSection({ contract }: { contract: ServiceContract }) {
  const figures = contract.figures;
  return (
    <section aria-labelledby="andamento" className="flex flex-col gap-3">
      <SectionHeading id="andamento">{SERVICE_PAGE_TEXTS.progress}</SectionHeading>
      <LabeledValueList>
        <LabeledValue
          label="Volume cobrado"
          value={
            <span className="flex flex-wrap items-center gap-3">
              <span className="tabular-nums" title={kilos(figures.billed_grams)}>
                {contract.estimated_quantity === null
                  ? sacks(figures.billed_grams)
                  : `${sacks(figures.billed_grams).replace(/\s?sc$/, "")} de ${sacks(contract.estimated_quantity)}`}
              </span>
              {contract.estimated_quantity !== null ? (
                <>
                  <ProgressBar progress={figures.progress} />
                  <span className="text-sm text-muted-foreground">{`${percentOf(figures.progress)}% da estimativa`}</span>
                </>
              ) : null}
            </span>
          }
        />
        <LabeledValue label="Valor cobrado" value={<Money value={figures.billed_amount} />} />
        <LabeledValue label="Recebido" value={<Money value={figures.received} />} />
        {figures.received_by_encontro ? (
          <LabeledValue label={ENCONTRO_PART_LABEL} value={<Money value={figures.received_by_encontro} />} />
        ) : null}
        <LabeledValue label="A receber" value={<Money value={figures.open} />} />
      </LabeledValueList>
    </section>
  );
}

function LinkSituation({ link, contract, canStatements }: { link: ServiceTicketLink; contract: ServiceContract; canStatements: boolean }) {
  const billed = link.statement_id !== null;
  return (
    <span className="flex flex-col items-start gap-1">
      {billed && link.statement_id ? (
        canStatements ? (
          <Link href={statementPath(contract.id, link.statement_id)} className="rounded-md focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring">
            <BilledBadge />
          </Link>
        ) : (
          <BilledBadge />
        )
      ) : link.ticket && hasDrying(contract) && isNotBillable(moistureOf(link.ticket)) ? (
        <NotBillableMark ticket={link.ticket} billed={false} />
      ) : (
        <UnbilledBadge />
      )}
      {link.changed_after_billing ? <ChangedAfterBillingBadge /> : null}
    </span>
  );
}

function TicketsSection({ contract, onCount }: { contract: ServiceContract; onCount: (count: number | undefined) => void }) {
  const queryClient = useQueryClient();
  const canUpdate = useCan("service_contract:update");
  const canTickets = useCan("ticket:read");
  const canStatements = useCan("service_statement:read");
  const [page, setPage] = useQueryState("tickets_pagina", parseAsInteger.withDefault(1));
  const links = useTicketLinks(contract.id, { page, per_page: LINKS_PAGE_SIZE });
  const unlink = useUnlinkTicket(contract.id);
  const [unlinking, setUnlinking] = useState<ServiceTicketLink | null>(null);
  const chargeCreated = useRef(false);
  const total = links.data?.meta.total;
  const open = contract.status === "open";
  const drying = hasDrying(contract);
  const perPoint = hasPointLine(contract);
  const basis = contract.billing_basis;
  useEffect(() => {
    onCount(total);
  }, [total, onCount]);

  const codeOf = (link: ServiceTicketLink) => link.ticket?.scale_code ?? SERVICE_PAGE_TEXTS.removedTicket;
  const actionsOf = (link: ServiceTicketLink): RowAction[] => {
    const actions: RowAction[] = [];
    if (canTickets && link.ticket) actions.push({ kind: "link", label: SERVICE_PAGE_TEXTS.seeTicket, href: ticketPath(link.ticket_id) });
    if (canStatements && link.statement_id) {
      actions.push({ kind: "link", label: SERVICE_PAGE_TEXTS.seeStatement, href: statementPath(contract.id, link.statement_id) });
    }
    if (canUpdate && open) {
      actions.push({
        kind: "select",
        label: SERVICE_PAGE_TEXTS.unlink,
        onSelect: () => setUnlinking(link),
        disabledHint: link.statement_id ? SERVICE_PAGE_TEXTS.unlinkBlocked : null,
      });
    }
    return actions;
  };

  const helper = createDataTableColumnHelper<ServiceTicketLink>();
  const columns = helper.columns([
    helper.display({
      id: "ticket",
      header: "Ticket",
      cell: (info) =>
        info.row.original.ticket ? (
          <TicketCode id={info.row.original.ticket_id} code={info.row.original.ticket.scale_code} canOpen={canTickets} />
        ) : (
          <span>{SERVICE_PAGE_TEXTS.removedTicket}</span>
        ),
    }),
    helper.display({
      id: "weighing",
      header: "Pesagem",
      meta: { className: "whitespace-normal" },
      cell: (info) => <DateTime value={info.row.original.ticket?.second_weighing_at ?? null} />,
    }),
    helper.display({
      id: "net",
      header: basis === "net_before_discounts" ? "Peso líquido (cobrado)" : "Peso líquido",
      meta: { align: "right", className: "whitespace-normal" },
      cell: (info) => <KilosOverSacks grams={info.row.original.ticket ? info.row.original.ticket.net_weight_kg * 1000 : null} />,
    }),
    helper.display({
      id: "final",
      header: basis === "final_after_discounts" ? "Peso final (cobrado)" : "Peso final",
      meta: { align: "right", className: "whitespace-normal" },
      cell: (info) => <KilosOverSacks grams={info.row.original.ticket?.final_weight_grams ?? null} />,
    }),
    ...(drying
      ? [
          helper.display({
            id: "moisture",
            header: "Umidade",
            cell: (info) =>
              info.row.original.ticket ? (
                <MoistureCell ticket={info.row.original.ticket} perPoint={perPoint} billed={info.row.original.statement_id !== null} />
              ) : null,
          }),
        ]
      : []),
    helper.display({
      id: "situation",
      header: "Situação",
      cell: (info) => <LinkSituation link={info.row.original} contract={contract} canStatements={canStatements} />,
    }),
    helper.display({
      id: "actions",
      header: "Ações",
      meta: { align: "right", hiddenHeader: true },
      cell: (info) => <RowActions label={`Ações do ticket ${codeOf(info.row.original)}`} actions={actionsOf(info.row.original)} />,
    }),
  ]);

  const suggestButton =
    canUpdate && open ? (
      <Button asChild variant="outline">
        <Link href={suggestionsPath(contract.id)}>{SERVICE_PAGE_TEXTS.suggest}</Link>
      </Button>
    ) : null;

  return (
    <section aria-labelledby="tickets" className="flex flex-col gap-3">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <SectionHeading id="tickets">{`${SERVICE_PAGE_TEXTS.tickets} (${total ?? 0})`}</SectionHeading>
        {suggestButton}
      </div>
      <p className="text-sm text-muted-foreground">{SERVICE_PAGE_TEXTS.ticketsLine}</p>
      <DataTable<ServiceTicketLink>
        caption={`Tickets vinculados ao contrato de serviço ${contract.number}`}
        columns={columns}
        data={links.data?.data}
        total={total}
        getRowId={(link) => link.id}
        isPending={links.isPending}
        isFetching={links.isFetching}
        error={links.error}
        onRetry={() => void links.refetch()}
        empty={
          <EmptyState
            icon={Link2}
            title={SERVICE_PAGE_TEXTS.noTicketsTitle}
            description={open ? noTicketsText(contract.product_name) : SERVICE_PAGE_TEXTS.noTicketsClosed}
            action={suggestButton ?? undefined}
            headingLevel={3}
          />
        }
        pagination={{
          page,
          perPage: LINKS_PAGE_SIZE,
          onPageChange: (next) => void setPage(next),
          onPerPageChange: () => undefined,
          pageSizes: [LINKS_PAGE_SIZE],
        }}
        mobileRow={(link) => (
          <div className="flex flex-col gap-1">
            <div className="flex items-start justify-between gap-2">
              <span className="flex flex-wrap items-center gap-2">
                {link.ticket ? (
                  <TicketCode id={link.ticket_id} code={link.ticket.scale_code} canOpen={canTickets} className="min-h-11 pt-2.5" />
                ) : (
                  <span>{SERVICE_PAGE_TEXTS.removedTicket}</span>
                )}
                <LinkSituation link={link} contract={contract} canStatements={canStatements} />
              </span>
              <RowActions label={`Ações do ticket ${codeOf(link)}`} actions={actionsOf(link)} />
            </div>
            {link.ticket ? (
              <span className="text-sm text-muted-foreground">
                <DateTime value={link.ticket.second_weighing_at} />
                {` · ${kilos(link.ticket.net_weight_kg * 1000)}`}
                {link.ticket.final_weight_grams !== null ? ` · ${kilos(link.ticket.final_weight_grams)}` : ""}
              </span>
            ) : null}
            {drying && link.ticket ? <MoistureCell ticket={link.ticket} perPoint={perPoint} billed={link.statement_id !== null} /> : null}
          </div>
        )}
      />
      <ConfirmDialog
        open={unlinking !== null}
        onOpenChange={(next) => {
          if (!next) setUnlinking(null);
        }}
        title={unlinking ? `Desvincular o ticket ${codeOf(unlinking)}?` : ""}
        description={
          unlinking ? (
            <span className="flex flex-col gap-2">
              <span>{SERVICE_PAGE_TEXTS.unlinkText}</span>
              <UnlinkWaiverNote contract={contract} link={unlinking} />
            </span>
          ) : (
            SERVICE_PAGE_TEXTS.unlinkText
          )
        }
        confirmLabel={SERVICE_PAGE_TEXTS.unlink}
        variant="default"
        pendingLabel={SERVICE_PAGE_TEXTS.unlinkPending}
        codes={["ticket_billed"]}
        onConfirm={async () => {
          if (!unlinking) return;
          let charge;
          try {
            charge = await unlink.mutateAsync(unlinking.ticket_id);
          } catch (error) {
            if (isNotFound(error)) {
              await refreshContract(queryClient, contract.id);
              return;
            }
            throw error;
          }
          chargeCreated.current = charge !== null;
          notify.success(charge ? unlinkedWithCharge(charge.quantity) : SERVICE_PAGE_TEXTS.unlinked);
        }}
        onCloseAutoFocus={(event) => {
          event.preventDefault();
          const created = chargeCreated.current;
          chargeCreated.current = false;
          window.setTimeout(() => {
            const target = created ? document.getElementById(CHARGES_SECTION_ID) : null;
            (target ?? document.getElementById("tickets"))?.focus();
          }, 0);
        }}
      />
    </section>
  );
}

function StatementsSection({
  contract,
  hasLinks,
  billInHeader,
  onCount,
}: {
  contract: ServiceContract;
  hasLinks: boolean;
  billInHeader: boolean;
  onCount: (count: number | undefined) => void;
}) {
  const canRead = useCan("service_statement:read");
  const canCreate = useCan("service_statement:create");
  const canReverse = useCan("service_statement:delete");
  const canTitles = useCan("title:read");
  const advice = useSettlementAdvice();
  const queryClient = useQueryClient();
  const statements = useContractStatements(contract.id, { enabled: canRead });
  const [reversing, setReversing] = useState<ServiceStatement | null>(null);
  const total = statements.data?.meta.total;
  const open = contract.status === "open";
  useEffect(() => {
    onCount(total);
  }, [total, onCount]);

  const billButton =
    canCreate && open ? (
      hasLinks ? (
        <Button asChild variant="outline">
          <Link href={newStatementPath(contract.id)}>{SERVICE_PAGE_TEXTS.bill}</Link>
        </Button>
      ) : (
        <span className="flex flex-col items-start gap-1">
          <Button type="button" variant="outline" disabled aria-describedby="medicao-sem-tickets">
            {SERVICE_PAGE_TEXTS.bill}
          </Button>
          <span id="medicao-sem-tickets" className="text-sm text-muted-foreground">
            {SERVICE_PAGE_TEXTS.linkFirst}
          </span>
        </span>
      )
    ) : null;

  const dateText = (statement: ServiceStatement) => formatCalendarDate(statement.issued_on);
  const actionsOf = (statement: ServiceStatement): RowAction[] => {
    const actions: RowAction[] = [
      { kind: "link", label: SERVICE_PAGE_TEXTS.seeStatement, href: statementPath(contract.id, statement.id) },
    ];
    if (canTitles && statement.status === "confirmed" && statement.title_id) {
      actions.push({ kind: "link", label: SERVICE_PAGE_TEXTS.seeTitle, href: receivablePath(statement.title_id) });
    }
    if (canReverse && statement.status === "confirmed") {
      actions.push({
        kind: "destructive",
        label: SERVICE_PAGE_TEXTS.reverse,
        onSelect: () => setReversing(statement),
        disabledHint: hasSettlements(statement) ? advice(STATEMENT_TEXTS.settled) : null,
      });
    }
    return actions;
  };

  const helper = createDataTableColumnHelper<ServiceStatement>();
  const columns = helper.columns([
    helper.display({
      id: "date",
      header: "Data",
      cell: (info) => (
        <TextLink href={statementPath(contract.id, info.row.original.id)}>
          <span className="tabular-nums">{dateText(info.row.original)}</span>
        </TextLink>
      ),
    }),
    helper.display({
      id: "tickets",
      header: "Tickets",
      meta: { align: "right" },
      cell: (info) => <span className="tabular-nums">{formatCount(ticketCount(info.row.original))}</span>,
    }),
    helper.display({
      id: "total",
      header: "Total",
      meta: { align: "right" },
      cell: (info) => <Money value={info.row.original.total} />,
    }),
    helper.display({
      id: "title",
      header: "Conta a receber",
      cell: (info) => <TitleSituation statement={info.row.original} canSeeTitles={canTitles} />,
    }),
    helper.display({
      id: "status",
      header: "Situação",
      cell: (info) => <StatementStatusBadge status={info.row.original.status} />,
    }),
    helper.display({
      id: "actions",
      header: "Ações",
      meta: { align: "right", hiddenHeader: true },
      cell: (info) => (
        <RowActions label={`Ações da medição de ${dateText(info.row.original)}`} actions={actionsOf(info.row.original)} />
      ),
    }),
  ]);

  return (
    <section aria-labelledby="medicoes" className="flex flex-col gap-3">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <SectionHeading id="medicoes">{`${SERVICE_PAGE_TEXTS.statements} (${total ?? 0})`}</SectionHeading>
        {canRead && (total ?? 0) > 0 && !billInHeader ? billButton : null}
      </div>
      {!canRead ? (
        <p className="text-sm text-muted-foreground">{SERVICE_PAGE_TEXTS.noStatementPermission}</p>
      ) : (
        <DataTable<ServiceStatement>
          caption={`Medições do contrato de serviço ${contract.number}`}
          columns={columns}
          data={statements.data?.data}
          total={total}
          getRowId={(statement) => statement.id}
          isPending={statements.isPending}
          isFetching={statements.isFetching}
          error={statements.error}
          onRetry={() => void statements.refetch()}
          empty={
            <EmptyState
              icon={Receipt}
              title={SERVICE_PAGE_TEXTS.noStatementsTitle}
              description={SERVICE_PAGE_TEXTS.noStatementsText}
              action={billButton ?? undefined}
              headingLevel={3}
            />
          }
          mobileRow={(statement) => (
            <div className="flex flex-col gap-1">
              <div className="flex items-start justify-between gap-2">
                <span className="flex flex-wrap items-center gap-2">
                  <TextLink href={statementPath(contract.id, statement.id)} className="min-h-11 pt-2.5">
                    {dateText(statement)}
                  </TextLink>
                  <Money value={statement.total} />
                  <StatementStatusBadge status={statement.status} />
                </span>
                <RowActions label={`Ações da medição de ${dateText(statement)}`} actions={actionsOf(statement)} />
              </div>
              <TitleSituation statement={statement} canSeeTitles={canTitles} />
            </div>
          )}
        />
      )}
      <ReverseStatementDialog
        statement={reversing}
        open={reversing !== null}
        onOpenChange={(next) => {
          if (!next) setReversing(null);
        }}
        contractClosed={!open}
        onDone={() => undefined}
        onGone={() => void statements.refetch()}
        onRefresh={() => void Promise.all([statements.refetch(), refreshContract(queryClient, contract.id)])}
        onCloseAutoFocus={(event) => {
          event.preventDefault();
          document.getElementById("medicoes")?.focus();
        }}
      />
    </section>
  );
}

type Dialog = "close" | "reopen" | "remove" | "number" | null;

function ContractView({ contract }: { contract: ServiceContract }) {
  const router = useRouter();
  const queryClient = useQueryClient();
  const canUpdate = useCan("service_contract:update");
  const isOwner = useIsOwner();
  const canDelete = useCan("service_contract:delete");
  const canBill = useCan("service_statement:create");
  const canHistory = useCan("change_record:read");
  const [dialog, setDialog] = useState<Dialog>(null);
  const [linksTotal, setLinksTotal] = useState<number | undefined>(undefined);
  const [statementsTotal, setStatementsTotal] = useState<number | undefined>(undefined);
  const copiesHeading = useRef<HTMLHeadingElement>(null);
  const copies = useMemo(() => serviceSignedCopies(contract), [contract]);
  const menuTrigger = useRef<HTMLButtonElement>(null);
  const open = contract.status === "open";
  const hasLinks = (linksTotal ?? 0) > 0;
  const title = fullName(contract);
  const refresh = () => void refreshContract(queryClient, contract.id);

  const primary =
    open && hasLinks && canBill ? (
      <Button asChild className="max-sm:w-full">
        <Link href={newStatementPath(contract.id)}>{SERVICE_PAGE_TEXTS.bill}</Link>
      </Button>
    ) : open && !hasLinks && canUpdate ? (
      <Button asChild className="max-sm:w-full">
        <Link href={suggestionsPath(contract.id)}>{SERVICE_PAGE_TEXTS.suggest}</Link>
      </Button>
    ) : null;
  const secondaryLink =
    open && hasLinks && canUpdate
      ? { label: SERVICE_PAGE_TEXTS.suggest, href: suggestionsPath(contract.id) }
      : open && !hasLinks && canBill && linksTotal !== undefined
        ? { label: SERVICE_PAGE_TEXTS.bill, href: newStatementPath(contract.id) }
        : null;
  const removeBlocked = hasLinks || (statementsTotal ?? 0) > 0;

  const menuItems = [
    secondaryLink ? (
      <DropdownMenuItem key="secondary" onSelect={() => router.push(secondaryLink.href)}>
        {secondaryLink.label}
      </DropdownMenuItem>
    ) : null,
    canUpdate && open ? (
      <DropdownMenuItem key="close" onSelect={() => setDialog("close")}>
        {SERVICE_PAGE_TEXTS.close}
      </DropdownMenuItem>
    ) : null,
    isOwner && !open ? (
      <DropdownMenuItem key="reopen" onSelect={() => setDialog("reopen")}>
        {SERVICE_PAGE_TEXTS.reopen}
      </DropdownMenuItem>
    ) : null,
    canHistory ? (
      <DropdownMenuItem key="history" onSelect={() => router.push(historyPath("service_contract", contract.id))}>
        {SERVICE_PAGE_TEXTS.history}
      </DropdownMenuItem>
    ) : null,
  ].filter(Boolean);

  return (
    <div className="mx-auto flex w-full max-w-6xl flex-col gap-8">
      <DocumentTitle title={title} />
      <PageHeader
        title={title}
        breadcrumb={<PageBreadcrumb trail={[{ label: SERVICE_PAGE_TEXTS.listCrumb, href: SERVICE_CONTRACTS_PATH }]} current={contract.number} />}
        badges={
          <>
            <ServiceBadge />
            <ServiceStatusBadge status={contract.status} />
            <SignedBadgeLink signed={contract.signed} onGo={() => copiesHeading.current?.focus()} />
          </>
        }
        description={`${productLine(contract)} · ${periodText(contract.delivery_from, contract.delivery_until)}`}
        primaryAction={primary}
        actions={
          <>
            {canUpdate && open ? (
              <Button asChild variant="outline">
                <Link href={serviceContractEditPath(contract.id)}>{SERVICE_PAGE_TEXTS.edit}</Link>
              </Button>
            ) : null}
            {menuItems.length > 0 || canDelete ? (
              <DropdownMenu>
                <DropdownMenuTrigger asChild>
                  <Button ref={menuTrigger} type="button" variant="outline">
                    {SERVICE_PAGE_TEXTS.more}
                    <MoreHorizontal aria-hidden="true" />
                  </Button>
                </DropdownMenuTrigger>
                <DropdownMenuContent align="end">
                  {menuItems}
                  {canDelete ? (
                    <>
                      {menuItems.length > 0 ? <DropdownMenuSeparator /> : null}
                      <DropdownMenuItem
                        variant="destructive"
                        disabled={removeBlocked}
                        aria-describedby={removeBlocked ? "remover-bloqueado" : undefined}
                        onSelect={() => setDialog("remove")}
                        className="flex-col items-start"
                      >
                        {SERVICE_PAGE_TEXTS.remove}
                        {removeBlocked ? (
                          <span id="remover-bloqueado" className="text-xs text-muted-foreground">
                            {SERVICE_PAGE_TEXTS.removeBlocked}
                          </span>
                        ) : null}
                      </DropdownMenuItem>
                    </>
                  ) : null}
                </DropdownMenuContent>
              </DropdownMenu>
            ) : null}
          </>
        }
      />
      <div className="flex max-w-3xl flex-col gap-8">
        <Notices contract={contract} />
        <AboutSection contract={contract} onNumber={() => setDialog("number")} />
        <ProgressSection contract={contract} />
        <WaiverBalanceSection contract={contract} />
      </div>
      <ShortfallChargesSection contract={contract} />
      <TicketsSection contract={contract} onCount={setLinksTotal} />
      <StatementsSection contract={contract} hasLinks={hasLinks} billInHeader={open && hasLinks && canBill} onCount={setStatementsTotal} />
      <div className="max-w-3xl">
        <SignedCopiesSection contract={copies} headingRef={copiesHeading} />
      </div>
      {canHistory ? (
        <TextLink href={historyPath("service_contract", contract.id)}>{SERVICE_PAGE_TEXTS.seeHistory}</TextLink>
      ) : null}
      <CloseServiceContractDialog
        target={contract}
        open={dialog === "close"}
        onOpenChange={(next) => setDialog(next ? "close" : null)}
        onDone={() => undefined}
        onGone={refresh}
        onRefresh={refresh}
        onCloseAutoFocus={(event) => {
          event.preventDefault();
          focusPageHeading();
        }}
      />
      <ReopenServiceContractDialog
        target={contract}
        open={dialog === "reopen"}
        onOpenChange={(next) => setDialog(next ? "reopen" : null)}
        onDone={() => undefined}
        onGone={refresh}
        onRefresh={refresh}
        onCloseAutoFocus={(event) => {
          event.preventDefault();
          focusPageHeading();
        }}
      />
      <RemoveServiceContractDialog
        target={contract}
        open={dialog === "remove"}
        text={SERVICE_DIALOG_TEXTS.removePageText}
        onOpenChange={(next) => setDialog(next ? "remove" : null)}
        onDone={() => router.push(SERVICE_CONTRACTS_PATH)}
        onGone={() => router.push(SERVICE_CONTRACTS_PATH)}
        onRefresh={refresh}
      />
      <ServiceNumberDialog
        contract={contract}
        open={dialog === "number"}
        onOpenChange={(next) => setDialog(next ? "number" : null)}
        onGone={refresh}
        onRefresh={refresh}
      />
    </div>
  );
}

function ServiceContractLoader({ id }: { id: string }) {
  const contract = useServiceContract(id);
  const contractError = usePageError(contract);
  if (isForbidden(contractError)) return <ForbiddenState />;
  if (isNotFound(contractError)) return <NotFoundState listName="contratos de serviço" listHref={SERVICE_CONTRACTS_PATH} />;
  if (contract.isPending) {
    return (
      <div className="mx-auto w-full max-w-3xl">
        <div className="pb-3">
          <PageBreadcrumb trail={[{ label: SERVICE_PAGE_TEXTS.listCrumb, href: SERVICE_CONTRACTS_PATH }]} current="Contrato" />
        </div>
        <TitleSkeleton />
        <BlocksSkeleton blocks={4} />
      </div>
    );
  }
  if (!contract.data) {
    return (
      <div className="mx-auto w-full max-w-3xl">
        <PageHeader
          title={SERVICE_PAGE_TEXTS.listCrumb}
          breadcrumb={<PageBreadcrumb trail={[{ label: SERVICE_PAGE_TEXTS.listCrumb, href: SERVICE_CONTRACTS_PATH }]} current="Contrato" />}
        />
        <ErrorAlert message={errorMessage(contract.error)} onRetry={() => void contract.refetch()} />
      </div>
    );
  }
  return <ContractView contract={contract.data} />;
}

function Gate({ id }: { id: string }) {
  const canRead = useCan("service_contract:read");
  return canRead ? <ServiceContractLoader id={id} /> : <ForbiddenState />;
}

export function ServiceContractPage({ id }: { id: string }) {
  return (
    <GrainMerchantOnly>
      <Gate id={id} />
    </GrainMerchantOnly>
  );
}

