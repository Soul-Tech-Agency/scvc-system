"use client";

import { CheckCircle2, CircleAlert, Hourglass, Info, SearchX, TriangleAlert, Undo2, XCircle } from "lucide-react";
import Link from "next/link";
import { useRef, useState, type ReactNode } from "react";

import { DocumentTitle } from "@/components/shared/document-title";
import { EmptyState } from "@/components/shared/empty-state";
import { ErrorAlert } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { DateTime, Money, Quantity } from "@/components/shared/formatted-values";
import { PageBreadcrumb } from "@/components/shared/page-breadcrumb";
import { PageHeader } from "@/components/shared/page-header";
import { StatusBadge } from "@/components/shared/status-badge";
import { StillWaitingNotice } from "@/components/shared/still-waiting-notice";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { useActiveCompany, useCan, useIsOwner } from "@/lib/account/active-company-context";
import { errorMessage, isNetworkError } from "@/lib/api/api-error";
import { EMPTY_VALUE, formatDate, formatMoney } from "@/lib/formatters";
import { usePageError } from "@/lib/page-hold";
import { OUTDATED_CLOSING } from "@/lib/records/harvest-closings";
import { harvestText } from "@/lib/records/harvests";
import { formatQuantity } from "@/lib/units";
import { useWaitWindow } from "@/lib/wait-window";

import {
  HISTORY_PAGE_SIZE,
  useHarvestClosing,
  useHarvestClosings,
  type ClosingProduct,
  type HarvestClosing,
} from "../api/harvest-closings";
import { isForbidden, isNotFound } from "../lib/page-errors";
import {
  HARVESTS_PATH,
  harvestClosingPath,
  harvestPath,
  movementPath,
  newHarvestClosingPath,
  ticketPath,
} from "../lib/paths";
import { hasTechnicalSurplus } from "../schemas/harvest-closing-schema";
import { CarriedSurplus, TotalResult } from "./harvest-closing-form-page";
import { HarvestProductFigures } from "./harvest-product-figures";
import { ReopenHarvestClosingDialog } from "./reopen-harvest-closing-dialog";
import { RowActions } from "./row-actions";
import { TextLink } from "@/components/shared/text-link";

export const HARVEST_CLOSING_TEXTS = {
  crumb: "Fechamento",
  harvests: "Safras",
  partial: "Parcial",
  partialTitle: "Havia compras ou vendas sem preço quando a safra foi fechada.",
  reopened: "Reaberto",
  inForce: "Em vigor",
  more: "Mais ações do fechamento",
  reopen: "Reabrir safra",
  waitStock: "Espere o estoque responder.",
  closeAgain: "Fechar safra de novo",
  otherInForce: "Esta safra já tem outro fechamento em vigor.",
  viewInForce: "Ver o fechamento em vigor",
  outdatedTitle: "Este fechamento está desatualizado",
  outdatedOwner: "Para guardar os números de agora, reabra a safra e feche de novo.",
  outdatedMember: "Para guardar os números de agora, peça a um dono para reabrir a safra e feche de novo.",
  reopenedTitle: "Este fechamento foi reaberto",
  exMember: "Ex-membro",
  requested: "Aguardando o estoque",
  recorded: "Lançada no estoque",
  rejected: "Não lançada no estoque",
  requestedText: "O estoque está registrando a sobra. Costuma levar poucos segundos.",
  loadsSentence:
    "As cargas voltam para o estoque logo depois do ajuste e viram vendas aos compradores. Veja a situação de cada uma no ticket.",
  rejectedTitle: "A sobra não foi lançada no estoque",
  rejectedWhat:
    "O fechamento continua guardado, mas as cargas continuam recusadas pelo estoque. Registre a sobra à mão com um ajuste de estoque e relance os tickets. Se a carga for um ticket manual, um dono precisa reabrir a safra antes.",
  registerAdjustment: "Registrar ajuste",
  viewAdjustment: "Ver o ajuste no estoque",
  noSurplus: "Sem sobra técnica nesta safra.",
  coveredSurplus: "Sem sobra técnica: o estoque da companhia já cobria as cargas.",
  nothingMissing: "Nenhuma carga ficou sem entrada.",
  coveredLoads: "O estoque da companhia já cobria as cargas.",
  missingThen:
    "Quando a safra foi fechada, estas cargas estavam recusadas por falta de entrada e sem venda. Veja a situação de cada uma no ticket.",
  missingNegative: "Quando a safra foi fechada, o estoque da companhia estava negativo.",
  missingNegativeHelp: "O saldo volta ao certo quando a entrada que falta for registrada.",
  leftOut: "Quando a safra foi fechada, estas cargas foram deixadas de fora.",
  repostedLoads: "As outras cargas cabiam no estoque da companhia e foram lançadas de novo.",
  carriedHelp: "Vem de um fechamento reaberto.",
  lastLine:
    "Cargas pesadas depois do fechamento não entram aqui: elas saem do estoque mesmo sem saldo. Se o estoque da companhia ficar negativo nesta safra, registre a entrada que falta ou um ajuste de estoque, ou peça a um dono para reabrir a safra e fechar de novo. Compra e ticket manual só entram com a safra reaberta.",
  lastLineOwner:
    "Cargas pesadas depois do fechamento não entram aqui: elas saem do estoque mesmo sem saldo. Se o estoque da companhia ficar negativo nesta safra, registre a entrada que falta ou um ajuste de estoque, ou reabra a safra e feche de novo. Compra e ticket manual só entram com a safra reaberta.",
  history: "Fechamentos desta safra",
  notFoundTitle: "Fechamento não encontrado",
  notFoundText: "Confira o endereço ou volte para as safras.",
  backToHarvests: "Voltar para safras",
  offline: "Não foi possível atualizar. Confira a internet e tente de novo.",
  refresh: "Atualizar",
  reopenedStatus: "Fechamento reaberto. Você pode fechar a safra de novo.",
};

const REQUESTED = "requested";
const RECORDED = "recorded";
const REJECTED = "rejected";

function sacks(grams: number): string {
  return formatQuantity(grams, "sc");
}

function nameOrExMember(name: string | null): string {
  return name ?? HARVEST_CLOSING_TEXTS.exMember;
}

function isWaiting(closing: HarvestClosing): boolean {
  return closing.products.some((product) => product.surplus_status === REQUESTED);
}

export function rejectionText(code: string | null, productName: string, harvestName: string): string {
  switch (code) {
    case "invalid":
      return "O estoque não aceitou a quantidade da sobra.";
    case "product_not_found":
      return `O produto ${productName} não existe mais no estoque.`;
    case "harvest_not_found":
      return `A ${harvestText(harvestName)} não existe mais no estoque.`;
    default:
      return "O estoque recusou a sobra.";
  }
}

function adjustmentPath(productId: string, harvestId: string): string {
  return `/estoque/movimentos/novo?tipo=adjustment&produto=${productId}&dono=companhia&safra=${harvestId}`;
}

function SurplusBadge({ status }: { status: string | null }) {
  if (status === REQUESTED) return <StatusBadge variant="info" icon={Hourglass} label={HARVEST_CLOSING_TEXTS.requested} />;
  if (status === RECORDED) return <StatusBadge variant="success" icon={CheckCircle2} label={HARVEST_CLOSING_TEXTS.recorded} />;
  if (status === REJECTED) return <StatusBadge variant="destructive" icon={XCircle} label={HARVEST_CLOSING_TEXTS.rejected} />;
  return null;
}

function LoadsTable({ tickets, caption }: { tickets: ClosingProduct["tickets"]; caption: string }) {
  const canReadTickets = useCan("ticket:read");
  return (
    <div className="surface">
      <Table className="max-sm:block max-sm:[&_tbody]:block max-sm:[&_thead]:sr-only">
        <caption className="sr-only">{caption}</caption>
        <TableHeader>
          <TableRow className="hover:bg-transparent">
            <TableHead scope="col" className="bg-muted px-3">
              Ticket
            </TableHead>
            <TableHead scope="col" className="bg-muted px-3">
              Pesado em
            </TableHead>
            <TableHead scope="col" className="bg-muted px-3">
              Comprador
            </TableHead>
            <TableHead scope="col" className="bg-muted px-3 text-right">
              Quantidade
            </TableHead>
            <TableHead scope="col" className="bg-muted px-3">
              <span className="sr-only">Ticket</span>
            </TableHead>
          </TableRow>
        </TableHeader>
        <TableBody>
          {tickets.map((ticket) => {
            const code = ticket.ticket_scale_code ?? EMPTY_VALUE;
            return (
              <TableRow key={ticket.ticket_id} className="hover:bg-transparent max-sm:flex max-sm:flex-col max-sm:py-2">
                <TableCell className="px-3 font-medium max-sm:py-1">
                  <span className="sm:hidden">Ticket </span>
                  {code}
                </TableCell>
                <TableCell className="px-3 max-sm:py-0 max-sm:text-sm">
                  <DateTime value={ticket.second_weighing_at} />
                </TableCell>
                <TableCell className="px-3 whitespace-normal max-sm:py-0 max-sm:text-sm">{ticket.customer_name ?? EMPTY_VALUE}</TableCell>
                <TableCell className="px-3 text-right max-sm:py-1 max-sm:text-left">
                  <Quantity value={ticket.quantity} unit="sc" also="kg" layout="inline" />
                </TableCell>
                <TableCell className="px-3 max-sm:py-0">
                  {canReadTickets ? (
                    <TextLink href={ticketPath(ticket.ticket_id)} className="max-md:inline-flex max-md:min-h-11 max-md:items-center">
                      Ver o ticket{" "}<span className="sr-only">{code}</span>
                    </TextLink>
                  ) : null}
                </TableCell>
              </TableRow>
            );
          })}
        </TableBody>
      </Table>
    </div>
  );
}

function missingHelp(isOwner: boolean): string {
  return `Para virarem venda, registre a entrada que falta e relance cada ticket. O fechamento vai aparecer como desatualizado; para atualizar os números, ${isOwner ? "reabra" : "peça a um dono para reabrir a safra"} e feche de novo. Se a entrada for uma compra ou um ticket manual, ou se a carga for um ticket manual, um dono precisa reabrir a safra antes: registre a entrada e feche de novo, e as cargas são lançadas no fechamento.`;
}

function MissingEntry({ product, reopened }: { product: ClosingProduct; reopened: boolean }) {
  const isOwner = useIsOwner();
  const missing = product.missing_quantity ?? 0;
  if (missing === 0) {
    if (product.tickets.some((ticket) => ticket.refused !== null)) return null;
    return <p>{product.tickets.length > 0 ? HARVEST_CLOSING_TEXTS.coveredLoads : HARVEST_CLOSING_TEXTS.nothingMissing}</p>;
  }
  return (
    <div className="flex flex-col gap-1">
      <p className="font-medium tabular-nums">{`Falta entrada: ${sacks(missing)} (${formatQuantity(missing, "kg")})`}</p>
      {product.tickets.some((ticket) => ticket.refused === "lacks_entry") ? (
        <>
          <p>{HARVEST_CLOSING_TEXTS.missingThen}</p>
          {reopened ? null : <p>{missingHelp(isOwner)}</p>}
        </>
      ) : (
        <p>
          {HARVEST_CLOSING_TEXTS.missingNegative}
          {reopened ? null : ` ${HARVEST_CLOSING_TEXTS.missingNegativeHelp}`}
        </p>
      )}
    </div>
  );
}

function SurplusBlock({
  product,
  closing,
  timedOut,
  refreshing,
  onRefresh,
}: {
  product: ClosingProduct;
  closing: HarvestClosing;
  timedOut: boolean;
  refreshing: boolean;
  onRefresh: () => void;
}) {
  const canReadMovements = useCan("movement:read");
  const canCreateMovements = useCan("movement:create");
  const name = product.product_name ?? "Produto";
  const id = product.product_id;
  const status = product.surplus_status;
  const reopened = closing.status === "reopened";
  const hasSurplus = product.surplus_quantity > 0;
  const withSurplus = hasTechnicalSurplus(product);
  const lacking = product.tickets.filter((ticket) => ticket.refused === "lacks_entry");
  const leftOut = product.tickets.filter((ticket) => ticket.refused === "left_out");
  const onlyNegative = (product.missing_quantity ?? 0) > 0 && lacking.length === 0;
  const title = withSurplus ? "Sobra técnica" : onlyNegative ? "Estoque negativo" : "Cargas recusadas";
  const reposted = product.tickets.filter((ticket) => ticket.refused === null);

  return (
    <section aria-labelledby={`sobra-${id}`} className="flex flex-col gap-3">
      <div className="flex flex-wrap items-center gap-x-3 gap-y-2">
        <h3 id={`sobra-${id}`} className="font-semibold">{`${title} de ${name}`}</h3>
        <SurplusBadge status={status} />
      </div>
      <CarriedSurplus product={product} help={HARVEST_CLOSING_TEXTS.carriedHelp} />
      {!withSurplus ? (
        <MissingEntry product={product} reopened={reopened} />
      ) : hasSurplus ? (
        <p className="tabular-nums">
          {`${sacks(product.surplus_quantity)} (${formatQuantity(product.surplus_quantity, "kg")}) × ${
            product.surplus_price_per_sack === null ? EMPTY_VALUE : `${formatMoney(product.surplus_price_per_sack)} / sc`
          } = ${formatMoney(product.surplus_value)}`}
        </p>
      ) : (
        <p>{product.tickets.length > 0 ? HARVEST_CLOSING_TEXTS.coveredSurplus : HARVEST_CLOSING_TEXTS.noSurplus}</p>
      )}
      {status === REQUESTED ? (
        <>
          <p>{HARVEST_CLOSING_TEXTS.requestedText}</p>
          {timedOut ? <StillWaitingNotice who="O estoque" onRefresh={onRefresh} refreshing={refreshing} /> : null}
        </>
      ) : null}
      {status === RECORDED ? (
        <div className="flex flex-col items-start gap-1">
          <p>{`O estoque da companhia ganhou ${sacks(product.surplus_quantity)} de ${name}.`}</p>
          {canReadMovements && product.surplus_movement_id ? (
            <TextLink href={movementPath(product.surplus_movement_id)} className="max-md:inline-flex max-md:min-h-11 max-md:items-center">
              {HARVEST_CLOSING_TEXTS.viewAdjustment}
            </TextLink>
          ) : null}
        </div>
      ) : null}
      {status === REJECTED ? (
        <Alert variant="destructive" role="status">
          <CircleAlert aria-hidden="true" />
          <AlertTitle>{HARVEST_CLOSING_TEXTS.rejectedTitle}</AlertTitle>
          <AlertDescription className="flex flex-col items-start gap-2">
            <p>{rejectionText(product.surplus_rejection_code, name, closing.harvest_name ?? "")}</p>
            {product.surplus_rejection_code !== null &&
            !["invalid", "product_not_found", "harvest_not_found"].includes(product.surplus_rejection_code) ? (
              <p className="text-muted-foreground">{`Código: ${product.surplus_rejection_code}`}</p>
            ) : null}
            {reopened ? null : <p>{HARVEST_CLOSING_TEXTS.rejectedWhat}</p>}
            {canCreateMovements && !reopened ? (
              <Button asChild variant="outline" className="text-foreground">
                <Link href={adjustmentPath(id, closing.harvest_id)}>{HARVEST_CLOSING_TEXTS.registerAdjustment}</Link>
              </Button>
            ) : null}
          </AlertDescription>
        </Alert>
      ) : null}
      {lacking.length > 0 ? <LoadsTable tickets={lacking} caption={`Cargas que ficaram sem entrada, de ${name}`} /> : null}
      {leftOut.length > 0 ? (
        <>
          <p>{HARVEST_CLOSING_TEXTS.leftOut}</p>
          <LoadsTable tickets={leftOut} caption={`Cargas deixadas de fora, de ${name}`} />
        </>
      ) : null}
      {!withSurplus && lacking.length + leftOut.length > 0 && reposted.length > 0 ? <p>{HARVEST_CLOSING_TEXTS.repostedLoads}</p> : null}
      {reposted.length > 0 ? (
        <LoadsTable
          tickets={reposted}
          caption={withSurplus ? `Cargas que formaram a sobra de ${name}` : `Cargas lançadas de novo, de ${name}`}
        />
      ) : null}
      {status === RECORDED && reposted.length > 0 ? (
        <p className="text-sm text-muted-foreground">{HARVEST_CLOSING_TEXTS.loadsSentence}</p>
      ) : null}
    </section>
  );
}

function History({ closing, closings }: { closing: HarvestClosing; closings: readonly HarvestClosing[] }) {
  if (closings.length < 2) return null;
  return (
    <section aria-labelledby="historico" className="flex flex-col gap-3">
      <h2 id="historico" className="text-lg font-semibold">
        {HARVEST_CLOSING_TEXTS.history}
      </h2>
      <div className="surface">
        <Table>
          <caption className="sr-only">{`Fechamentos da ${harvestText(closing.harvest_name ?? "")}`}</caption>
          <TableHeader>
            <TableRow className="hover:bg-transparent">
              <TableHead scope="col" className="bg-muted px-3">
                Fechada em
              </TableHead>
              <TableHead scope="col" className="bg-muted px-3">
                Por
              </TableHead>
              <TableHead scope="col" className="bg-muted px-3">
                Situação
              </TableHead>
              <TableHead scope="col" className="bg-muted px-3 text-right">
                Resultado total
              </TableHead>
              <TableHead scope="col" className="bg-muted px-3">
                <span className="sr-only">Abrir</span>
              </TableHead>
            </TableRow>
          </TableHeader>
          <TableBody>
            {closings.map((row) => {
              const current = row.id === closing.id;
              return (
                <TableRow key={row.id} aria-current={current ? "page" : undefined} className="hover:bg-transparent">
                  <TableCell className="px-3">
                    <DateTime value={row.closed_at} />
                  </TableCell>
                  <TableCell className="px-3 whitespace-normal">{nameOrExMember(row.closed_by_name)}</TableCell>
                  <TableCell className="px-3">
                    {row.status === "reopened" ? (
                      <StatusBadge variant="secondary" icon={Undo2} label={HARVEST_CLOSING_TEXTS.reopened} />
                    ) : (
                      <StatusBadge variant="success" icon={CheckCircle2} label={HARVEST_CLOSING_TEXTS.inForce} />
                    )}
                  </TableCell>
                  <TableCell className="px-3 text-right">
                    <Money value={row.total_result} />
                  </TableCell>
                  <TableCell className="px-3">
                    {current ? null : (
                      <TextLink href={harvestClosingPath(row.id)} className="max-md:inline-flex max-md:min-h-11 max-md:items-center">
                        Ver{" "}<span className="sr-only">{`o fechamento de ${formatDate(row.closed_at)}`}</span>
                      </TextLink>
                    )}
                  </TableCell>
                </TableRow>
              );
            })}
          </TableBody>
        </Table>
      </div>
    </section>
  );
}

function ClosingSkeleton() {
  return (
    <div role="status" aria-busy="true" className="flex flex-col gap-4">
      <span className="sr-only">Carregando…</span>
      <Skeleton className="h-14" />
      <Skeleton className="h-12 w-48" />
      <Skeleton className="h-40" />
    </div>
  );
}

type Track = { key: string; closing: HarvestClosing | null; text: string };

function statusKey(closing: HarvestClosing): string {
  return closing.products.map((product) => `${product.product_id}:${product.surplus_status ?? ""}`).join("|");
}

function settledText(previous: HarvestClosing | null, next: HarvestClosing): string {
  if (!previous) return "";
  const lines = next.products.flatMap((product) => {
    const before = previous.products.find((item) => item.product_id === product.product_id);
    if (before?.surplus_status !== REQUESTED || product.surplus_status === REQUESTED) return [];
    const name = product.product_name ?? "Produto";
    if (product.surplus_status === RECORDED) return [`Sobra de ${name}: lançada no estoque.`];
    if (product.surplus_status === REJECTED) return [`Sobra de ${name}: não lançada no estoque.`];
    return [];
  });
  return lines.join(" ");
}

function ClosingView({ id }: { id: string }) {
  const wait = useWaitWindow();
  const isOwner = useIsOwner();
  const canClose = useCan("harvest_closing:create");
  const canReadHarvests = useCan("harvest:read");
  const company = useActiveCompany();
  const isMerchant = company?.company.kind === "grain_merchant";
  const query = useHarvestClosing(id, wait.refetchWhile(isWaiting));
  const queryError = usePageError(query);
  const data = query.data;
  const history = useHarvestClosings(data?.harvest_id ?? null, HISTORY_PAGE_SIZE, { enabled: data !== undefined });
  const [reopening, setReopening] = useState(false);
  const [announcement, setAnnouncement] = useState("");
  const [track, setTrack] = useState<Track>({ key: "", closing: null, text: "" });
  const justReopened = useRef(false);

  if (data && statusKey(data) !== track.key) {
    setTrack({ key: statusKey(data), closing: data, text: settledText(track.closing, data) || track.text });
  }

  const refresh = () => {
    wait.restart();
    void query.refetch();
  };

  if (query.isPending) {
    return (
      <div className="mx-auto w-full max-w-3xl">
        <PageHeader title="Fechamento da safra" />
        <ClosingSkeleton />
      </div>
    );
  }
  if (isForbidden(queryError)) return <ForbiddenState />;
  if (isNotFound(queryError)) {
    return (
      <div className="mx-auto w-full max-w-3xl">
        <EmptyState
          icon={SearchX}
          title={HARVEST_CLOSING_TEXTS.notFoundTitle}
          description={HARVEST_CLOSING_TEXTS.notFoundText}
          headingLevel={1}
          action={
            <Button asChild variant="outline">
              <Link href={HARVESTS_PATH}>{HARVEST_CLOSING_TEXTS.backToHarvests}</Link>
            </Button>
          }
        />
      </div>
    );
  }
  if (!data) {
    return (
      <div className="mx-auto w-full max-w-3xl">
        <PageHeader title="Fechamento da safra" />
        <ErrorAlert message={errorMessage(query.error)} onRetry={() => void query.refetch()} />
      </div>
    );
  }

  const title = `Fechamento da ${harvestText(data.harvest_name ?? "")}`.trim();
  const reopened = data.status === "reopened";
  const waiting = isWaiting(data);
  const closings = history.data?.data ?? [];
  const inForce = closings.find((row) => row.status === "closed" && row.id !== data.id);
  const offline = query.isError && isNetworkError(query.error);
  const partialLines = data.partial
    ? data.products
        .filter((product) => product.bought_unpriced + product.sold_unpriced > 0)
        .map((product) => ({
          id: product.product_id,
          text: `Havia ${sacks(product.bought_unpriced + product.sold_unpriced)} sem preço quando a safra foi fechada: o resultado é parcial.`,
        }))
    : [];
  const grossKnown = data.products.filter((product) => product.gross_result !== null);
  const totals = {
    gross: grossKnown.length > 0 ? grossKnown.reduce((sum, product) => sum + (product.gross_result ?? 0), 0) : null,
    carried: data.products.reduce((sum, product) => sum + product.carried_surplus_value, 0),
    surplus: data.products.reduce((sum, product) => sum + (product.surplus_value ?? 0), 0),
  };

  let action: ReactNode = null;
  if (reopened && history.isSuccess) {
    action = inForce ? (
      <p className="flex flex-wrap items-center gap-x-3 text-sm">
        {HARVEST_CLOSING_TEXTS.otherInForce}
        <TextLink href={harvestClosingPath(inForce.id)} className="max-md:inline-flex max-md:min-h-11 max-md:items-center">
          {HARVEST_CLOSING_TEXTS.viewInForce}
        </TextLink>
      </p>
    ) : canClose ? (
      <Button asChild className="max-sm:w-full">
        <Link href={newHarvestClosingPath(data.harvest_id)}>{HARVEST_CLOSING_TEXTS.closeAgain}</Link>
      </Button>
    ) : null;
  }

  return (
    <div className="mx-auto flex w-full max-w-3xl flex-col" aria-busy={query.isFetching || undefined}>
      <DocumentTitle title={title} />
      <PageHeader
        title={title}
        breadcrumb={
          canReadHarvests ? (
            <PageBreadcrumb
              trail={[
                { label: HARVEST_CLOSING_TEXTS.harvests, href: HARVESTS_PATH },
                ...(data.harvest_name ? [{ label: data.harvest_name, href: harvestPath(data.harvest_id) }] : []),
              ]}
              current={HARVEST_CLOSING_TEXTS.crumb}
            />
          ) : undefined
        }
        badges={
          data.partial || data.outdated || reopened ? (
            <>
              {reopened ? <StatusBadge variant="secondary" icon={Undo2} label={HARVEST_CLOSING_TEXTS.reopened} /> : null}
              {data.partial ? (
                <StatusBadge
                  variant="warning"
                  icon={TriangleAlert}
                  label={HARVEST_CLOSING_TEXTS.partial}
                  title={HARVEST_CLOSING_TEXTS.partialTitle}
                />
              ) : null}
              {data.outdated ? (
                <StatusBadge
                  variant="warning"
                  icon={TriangleAlert}
                  label={OUTDATED_CLOSING.label}
                  title={OUTDATED_CLOSING.title}
                />
              ) : null}
            </>
          ) : undefined
        }
        description={`Fechada em ${formatDate(data.closed_at)} por ${nameOrExMember(data.closed_by_name)}.`}
        actions={
          isOwner && !reopened ? (
            <RowActions
              label={HARVEST_CLOSING_TEXTS.more}
              actions={[
                {
                  kind: "select",
                  label: HARVEST_CLOSING_TEXTS.reopen,
                  onSelect: () => setReopening(true),
                  disabledHint: waiting ? HARVEST_CLOSING_TEXTS.waitStock : null,
                },
              ]}
            />
          ) : undefined
        }
        primaryAction={action ?? undefined}
      />
      <p role="status" className="sr-only">
        {announcement || track.text}
      </p>
      <div className="flex flex-col gap-10">
        <div className="flex flex-col gap-3">
          {reopened ? (
            <Alert variant="warning" role="status">
              <TriangleAlert aria-hidden="true" />
              <AlertTitle>{HARVEST_CLOSING_TEXTS.reopenedTitle}</AlertTitle>
              <AlertDescription className="wrap-anywhere">
                {`Reaberto em ${formatDate(data.reopened_at)} por ${nameOrExMember(data.reopened_by_name)}. Motivo: ${
                  data.reopen_reason ?? EMPTY_VALUE
                }. Os números abaixo são os que ficaram guardados em ${formatDate(
                  data.closed_at,
                )}; a sobra e as vendas das cargas continuam como estão.`}
              </AlertDescription>
            </Alert>
          ) : data.outdated ? (
            <Alert variant="warning" role="status">
              <TriangleAlert aria-hidden="true" />
              <AlertTitle>{HARVEST_CLOSING_TEXTS.outdatedTitle}</AlertTitle>
              <AlertDescription>
                {`O estoque da safra mudou depois do fechamento. Os números abaixo são os que ficaram guardados em ${formatDate(
                  data.closed_at,
                )}. ${isOwner ? HARVEST_CLOSING_TEXTS.outdatedOwner : HARVEST_CLOSING_TEXTS.outdatedMember}`}
              </AlertDescription>
            </Alert>
          ) : (
            <Alert variant="info">
              <Info aria-hidden="true" />
              <AlertDescription>
                {`Estes números ficaram guardados em ${formatDate(data.closed_at)} e não mudam, mesmo que a safra continue recebendo vendas e tickets da balança.`}
              </AlertDescription>
            </Alert>
          )}
          {partialLines.map((line) => (
            <p key={line.id} className="text-sm">
              {line.text}
            </p>
          ))}
          {offline ? (
            <div className="flex flex-wrap items-center gap-x-3 gap-y-2 text-sm">
              <p className="text-muted-foreground">{HARVEST_CLOSING_TEXTS.offline}</p>
              <Button type="button" variant="outline" size="sm" className="max-md:h-11" onClick={refresh}>
                {HARVEST_CLOSING_TEXTS.refresh}
              </Button>
            </div>
          ) : null}
        </div>
        <TotalResult totals={totals} total={data.total_result} />
        {data.products.map((product) => (
          <div key={product.product_id} className="flex flex-col gap-6">
            <HarvestProductFigures
              product={product}
              harvestId={data.harvest_id}
              harvestName={data.harvest_name ?? ""}
              mode="kept"
              isClosed={!reopened || inForce !== undefined}
            />
            {isMerchant || product.surplus_quantity > 0 || (product.missing_quantity ?? 0) > 0 ? (
              <SurplusBlock
                product={product}
                closing={data}
                timedOut={wait.timedOut}
                refreshing={query.isFetching}
                onRefresh={refresh}
              />
            ) : null}
          </div>
        ))}
        {isMerchant && !reopened ? (
          <p className="max-w-prose text-sm text-muted-foreground">
            {isOwner ? HARVEST_CLOSING_TEXTS.lastLineOwner : HARVEST_CLOSING_TEXTS.lastLine}
          </p>
        ) : null}
        <History closing={data} closings={closings} />
      </div>
      <ReopenHarvestClosingDialog
        closing={data}
        open={reopening}
        onOpenChange={setReopening}
        onRefresh={refresh}
        onReopened={() => {
          justReopened.current = true;
          setAnnouncement(HARVEST_CLOSING_TEXTS.reopenedStatus);
        }}
        onCloseAutoFocus={(event) => {
          if (!justReopened.current) return;
          justReopened.current = false;
          event.preventDefault();
          const heading = document.querySelector<HTMLElement>("h1");
          heading?.setAttribute("tabindex", "-1");
          heading?.focus();
        }}
      />
    </div>
  );
}

export function HarvestClosingPage({ id }: { id: string }) {
  const canRead = useCan("finance_report:read");
  return canRead ? <ClosingView id={id} /> : <ForbiddenState />;
}
