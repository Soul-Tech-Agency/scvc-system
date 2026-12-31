"use client";

import { useQueryClient } from "@tanstack/react-query";
import { Info, MoreHorizontal, TriangleAlert, Undo2 } from "lucide-react";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { useRef, useState } from "react";

import { DocumentTitle } from "@/components/shared/document-title";
import { ErrorAlert } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { Money } from "@/components/shared/formatted-values";
import { GrainMerchantOnly } from "@/components/shared/grain-merchant-only";
import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { NotFoundState } from "@/components/shared/not-found-state";
import { PageBreadcrumb } from "@/components/shared/page-breadcrumb";
import { PageHeader } from "@/components/shared/page-header";
import { TextLink } from "@/components/shared/text-link";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import { useCan, useIsOwner } from "@/lib/account/active-company-context";
import { errorMessage } from "@/lib/api/api-error";
import { focusPageHeading } from "@/lib/focus-page-heading";
import { formatCalendarDate, formatCount, formatDateTime, formatMoney } from "@/lib/formatters";
import { formatQuantity } from "@/lib/units";

import { useCategory } from "../../api/categories";
import { OverdueBadge, TitleStatusBadge } from "../../components/finance-badges";
import { BlocksSkeleton, TitleSkeleton } from "../../components/detail-parts";
import { historyPath } from "../../lib/paths";
import { isForbidden, isNotFound } from "../../lib/page-errors";
import { useSettlementAdvice } from "../../lib/settlement-advice";
import { refreshContract, useServiceContract, useStatement } from "../api/service-contracts";
import type { ServiceContract, ServiceStatement } from "../api/types";
import {
  SERVICE_CONTRACTS_PATH,
  basisLabel,
  fullName,
  hasPointLine,
  newStatementPath,
  receivablePath,
  serviceContractPath,
  ticketsText,
} from "../lib/names";
import { ChangedAfterBillingBadge, StatementStatusBadge, useBillAgainText } from "./service-badges";
import { ReopenServiceContractDialog } from "./service-contract-dialogs";
import { StatementItemsTable, billedGrams } from "./statement-items-table";
import { ReverseStatementDialog, ticketCount } from "./statement-reverse-dialog";
import { byEncontro } from "../../lib/encontro-texts";

export const STATEMENT_TEXTS = {
  reverse: "Estornar medição",
  more: "Mais ações",
  seeContract: "Ver o contrato",
  seeTitle: "Ver a conta a receber",
  history: "Ver histórico",
  historyLink: "Ver o histórico desta medição",
  about: "A medição",
  title: "Conta a receber",
  tickets: "Tickets cobrados",
  newStatement: "Gerar nova medição",
  reopen: "Reabrir contrato",
  closedLine: "O contrato está encerrado: para cobrar de novo, o dono precisa reabrir o contrato.",
  settled: "A conta a receber desta medição já tem baixa. Para estornar a medição, estorne antes as baixas.",
  zero: "Não há conta a receber: o total é R$ 0,00.",
  undone: "Desfeita com o estorno.",
  noTitlePermission: "Você não tem permissão para ver a conta a receber.",
};

export function statementTitle(statement: ServiceStatement, contract: ServiceContract | null): string {
  const date = `Medição de ${formatCalendarDate(statement.issued_on)}`;
  return contract ? `${date} · ${fullName(contract)}` : date;
}

export function reversedNotice(statement: ServiceStatement): string {
  const count = ticketCount(statement);
  const tickets = count === 1 ? "O ticket está livre" : `Os ${formatCount(count)} tickets estão livres`;
  return `Esta medição foi estornada em ${formatDateTime(statement.reversed_at)}. ${tickets} para uma nova medição.`;
}

export function changedNotice(count: number, billAgain: string): string {
  const head =
    count === 1
      ? "1 ticket desta medição foi alterado depois dela."
      : `${formatCount(count)} tickets desta medição foram alterados depois dela.`;
  return `${head} ${billAgain} Esta medição não muda sozinha.`;
}

export function hasSettlements(statement: ServiceStatement): boolean {
  return (
    statement.status === "confirmed" &&
    (statement.title_has_settlements === true || statement.title_status === "partial" || statement.title_status === "settled")
  );
}

function TitleBlock({ statement }: { statement: ServiceStatement }) {
  const canTitles = useCan("title:read");
  let body;
  if (statement.status === "reversed") body = <p>{STATEMENT_TEXTS.undone}</p>;
  else if (statement.total === 0 || statement.title_id === null) body = <p>{STATEMENT_TEXTS.zero}</p>;
  else if (!canTitles) body = <p>{STATEMENT_TEXTS.noTitlePermission}</p>;
  else {
    body = (
      <div className="flex flex-col gap-2">
        <div className="flex flex-wrap items-center gap-2">
          <TextLink href={receivablePath(statement.title_id)}>{statement.title_description ?? STATEMENT_TEXTS.seeTitle}</TextLink>
          {statement.title_status ? <TitleStatusBadge status={statement.title_status} kind="receivable" offsetOnly={statement.title_offset_only} /> : null}
          {statement.title_overdue ? <OverdueBadge /> : null}
        </div>
        <p className="text-sm tabular-nums">
          {[
            statement.title_next_due_on ? `Vence em ${formatCalendarDate(statement.title_next_due_on)}` : null,
            `Recebido ${formatMoney(statement.received_amount)} de ${formatMoney(statement.total)}`,
            statement.received_by_encontro_amount ? byEncontro(statement.received_by_encontro_amount) : null,
          ]
            .filter(Boolean)
            .join(" · ")}
        </p>
      </div>
    );
  }
  return (
    <section aria-labelledby="conta-a-receber" className="flex flex-col gap-3">
      <h2 id="conta-a-receber" className="text-lg font-semibold">
        {STATEMENT_TEXTS.title}
      </h2>
      {body}
    </section>
  );
}

function StatementView({ statement, contract }: { statement: ServiceStatement; contract: ServiceContract | null }) {
  const router = useRouter();
  const queryClient = useQueryClient();
  const canReverse = useCan("service_statement:delete");
  const canCreate = useCan("service_statement:create");
  const isOwner = useIsOwner();
  const canTitles = useCan("title:read");
  const canTickets = useCan("ticket:read");
  const canHistory = useCan("change_record:read");
  const advice = useSettlementAdvice();
  const billAgain = useBillAgainText();
  const category = useCategory(statement.category_id);
  const [dialog, setDialog] = useState<"reverse" | "reopen" | null>(null);
  const reverseButton = useRef<HTMLButtonElement>(null);
  const reversed = useRef(false);
  const reopenButton = useRef<HTMLButtonElement>(null);
  const reopened = useRef(false);
  const confirmed = statement.status === "confirmed";
  const settled = hasSettlements(statement);
  const contractOpen = contract?.status === "open";
  const contractClosed = contract?.status === "closed";
  const changed = new Set(
    (contract?.flagged_tickets ?? []).filter((each) => each.statement_id === statement.id).map((each) => each.ticket_id),
  );
  const title = statementTitle(statement, contract);
  const dateText = formatCalendarDate(statement.issued_on);
  const refresh = () =>
    void Promise.all([
      refreshContract(queryClient, statement.service_contract_id),
      queryClient.invalidateQueries({ queryKey: ["finance", "service-statements"] }),
    ]);

  return (
    <div className="mx-auto flex w-full max-w-6xl flex-col gap-8">
      <DocumentTitle title={title} />
      <PageHeader
        title={title}
        breadcrumb={
          contract ? (
            <PageBreadcrumb
              trail={[
                { label: "Contratos de serviço", href: SERVICE_CONTRACTS_PATH },
                { label: contract.number, href: serviceContractPath(contract.id) },
              ]}
              current={`Medição de ${dateText}`}
            />
          ) : undefined
        }
        badges={<StatementStatusBadge status={statement.status} />}
        description={`${ticketsText(ticketCount(statement))} · ${formatQuantity(billedGrams(statement.items), "sc")} · ${formatMoney(statement.total)}`}
        actions={
          <>
            {canReverse && confirmed && !settled ? (
              <Button ref={reverseButton} type="button" variant="outline" onClick={() => setDialog("reverse")}>
                <Undo2 aria-hidden="true" />
                {STATEMENT_TEXTS.reverse}
              </Button>
            ) : null}
            <DropdownMenu>
              <DropdownMenuTrigger asChild>
                <Button type="button" variant="outline">
                  {STATEMENT_TEXTS.more}
                  <MoreHorizontal aria-hidden="true" />
                </Button>
              </DropdownMenuTrigger>
              <DropdownMenuContent align="end">
                {contract ? (
                  <DropdownMenuItem onSelect={() => router.push(serviceContractPath(contract.id))}>
                    {STATEMENT_TEXTS.seeContract}
                  </DropdownMenuItem>
                ) : null}
                {canTitles && confirmed && statement.title_id ? (
                  <DropdownMenuItem onSelect={() => router.push(receivablePath(statement.title_id ?? ""))}>
                    {STATEMENT_TEXTS.seeTitle}
                  </DropdownMenuItem>
                ) : null}
                {canHistory ? (
                  <DropdownMenuItem onSelect={() => router.push(historyPath("service_statement", statement.id))}>
                    {STATEMENT_TEXTS.history}
                  </DropdownMenuItem>
                ) : null}
                {canReverse && confirmed && settled ? (
                  <DropdownMenuItem disabled aria-describedby="estorno-bloqueado" className="flex-col items-start">
                    {STATEMENT_TEXTS.reverse}
                    <span id="estorno-bloqueado" className="text-xs text-muted-foreground">
                      {advice(STATEMENT_TEXTS.settled)}
                    </span>
                  </DropdownMenuItem>
                ) : null}
              </DropdownMenuContent>
            </DropdownMenu>
          </>
        }
      />
      <div className="flex max-w-3xl flex-col gap-8">
        <div className="flex flex-col gap-3">
          {changed.size > 0 ? (
            <Alert variant="warning" role="status">
              <TriangleAlert aria-hidden="true" />
              <AlertDescription>{changedNotice(changed.size, billAgain)}</AlertDescription>
            </Alert>
          ) : null}
          {statement.status === "reversed" ? (
            <Alert variant="info" role="status">
              <Info aria-hidden="true" />
              <AlertDescription className="flex flex-col items-start gap-3">
                <p>{reversedNotice(statement)}</p>
                {contractClosed ? <p>{STATEMENT_TEXTS.closedLine}</p> : null}
                {contract && contractOpen && canCreate ? (
                  <Button asChild variant="outline">
                    <Link href={newStatementPath(contract.id)}>{STATEMENT_TEXTS.newStatement}</Link>
                  </Button>
                ) : null}
                {contractClosed && isOwner ? (
                  <Button ref={reopenButton} type="button" variant="outline" onClick={() => setDialog("reopen")}>
                    {STATEMENT_TEXTS.reopen}
                  </Button>
                ) : null}
              </AlertDescription>
            </Alert>
          ) : null}
          {settled ? (
            <Alert variant="info" role="status">
              <Info aria-hidden="true" />
              <AlertDescription className="flex flex-col items-start gap-3">
                <p>{advice(STATEMENT_TEXTS.settled)}</p>
                {canTitles && statement.title_id ? (
                  <Button asChild variant="outline">
                    <Link href={receivablePath(statement.title_id)}>{STATEMENT_TEXTS.seeTitle}</Link>
                  </Button>
                ) : null}
              </AlertDescription>
            </Alert>
          ) : null}
        </div>
        <section aria-labelledby="a-medicao" className="flex flex-col gap-3">
          <h2 id="a-medicao" className="text-lg font-semibold">
            {STATEMENT_TEXTS.about}
          </h2>
          <LabeledValueList>
            <LabeledValue label="Data" value={dateText} />
            {contract ? (
              <>
                <LabeledValue label="Contrato" value={<TextLink href={serviceContractPath(contract.id)}>{fullName(contract)}</TextLink>} />
                <LabeledValue label="Peso cobrado" value={basisLabel(contract.billing_basis)} />
              </>
            ) : null}
            <LabeledValue label="Categoria" value={category.data?.name ?? null} />
            <LabeledValue label="Total" value={<Money value={statement.total} />} />
            {statement.reversed_at ? <LabeledValue label="Estornada em" value={formatDateTime(statement.reversed_at)} /> : null}
          </LabeledValueList>
        </section>
        <TitleBlock statement={statement} />
      </div>
      <section aria-labelledby="tickets-cobrados" className="flex flex-col gap-3">
        <h2 id="tickets-cobrados" className="text-lg font-semibold">
          {`${STATEMENT_TEXTS.tickets} (${formatCount(ticketCount(statement))})`}
        </h2>
        <StatementItemsTable
          items={statement.items}
          total={statement.total}
          caption={`Tickets cobrados na medição de ${dateText}`}
          serviceTypes={[...new Set(statement.items.map((item) => item.service_type))]}
          showMoisture={(contract !== null && hasPointLine(contract)) || statement.items.some((item) => item.pricing === "per_sack_per_moisture_point")}
          canTickets={canTickets}
          pageSize={50}
          marks={(ticketId) => (changed.has(ticketId) ? <ChangedAfterBillingBadge /> : null)}
        />
      </section>
      {canHistory ? <TextLink href={historyPath("service_statement", statement.id)}>{STATEMENT_TEXTS.historyLink}</TextLink> : null}
      <ReverseStatementDialog
        statement={statement}
        open={dialog === "reverse"}
        onOpenChange={(next) => setDialog(next ? "reverse" : null)}
        contractClosed={contractClosed}
        onDone={() => {
          reversed.current = true;
          refresh();
        }}
        onGone={refresh}
        onRefresh={refresh}
        onCloseAutoFocus={(event) => {
          event.preventDefault();
          const trigger = reverseButton.current;
          if (!reversed.current && trigger?.isConnected) trigger.focus();
          else focusPageHeading();
        }}
      />
      <ReopenServiceContractDialog
        target={contract}
        open={contract !== null && dialog === "reopen"}
        onOpenChange={(next) => setDialog(next ? "reopen" : null)}
        onDone={() => {
          reopened.current = true;
        }}
        onGone={refresh}
        onRefresh={refresh}
        onCloseAutoFocus={(event) => {
          event.preventDefault();
          const trigger = reopenButton.current;
          if (!reopened.current && trigger?.isConnected) trigger.focus();
          else focusPageHeading();
        }}
      />
    </div>
  );
}

function Loader({ contractId, id }: { contractId: string; id: string }) {
  const statement = useStatement(id);
  const canReadContract = useCan("service_contract:read");
  const contract = useServiceContract(contractId, { enabled: canReadContract });
  const back = canReadContract ? (
    <NotFoundState listName="o contrato" listHref={serviceContractPath(contractId)} />
  ) : (
    <NotFoundState listName="contratos de serviço" listHref={SERVICE_CONTRACTS_PATH} />
  );
  if (isForbidden(statement.error) || isForbidden(contract.error)) return <ForbiddenState />;
  if (isNotFound(statement.error) || isNotFound(contract.error)) return back;
  if (statement.data && statement.data.service_contract_id !== contractId) return back;
  if (statement.isPending || (canReadContract && contract.isPending)) {
    return (
      <div className="mx-auto w-full max-w-3xl">
        <TitleSkeleton />
        <BlocksSkeleton blocks={3} />
      </div>
    );
  }
  if (!statement.data || (canReadContract && !contract.data)) {
    const error = statement.error ?? contract.error;
    return (
      <div className="mx-auto w-full max-w-3xl">
        <ErrorAlert
          message={errorMessage(error)}
          onRetry={() => void Promise.all([statement.refetch(), canReadContract ? contract.refetch() : null])}
        />
      </div>
    );
  }
  return <StatementView statement={statement.data} contract={canReadContract ? (contract.data ?? null) : null} />;
}

function Gate({ contractId, id }: { contractId: string; id: string }) {
  const canRead = useCan("service_statement:read");
  return canRead ? <Loader contractId={contractId} id={id} /> : <ForbiddenState />;
}

export function StatementPage({ contractId, id }: { contractId: string; id: string }) {
  return (
    <GrainMerchantOnly>
      <Gate contractId={contractId} id={id} />
    </GrainMerchantOnly>
  );
}
