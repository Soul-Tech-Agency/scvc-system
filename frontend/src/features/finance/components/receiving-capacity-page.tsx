"use client";

import { ChevronDown, CircleHelp, Info, OctagonX, TriangleAlert } from "lucide-react";
import Link from "next/link";
import { useState, type ReactNode } from "react";

import { ErrorAlert } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { Money } from "@/components/shared/formatted-values";
import { NotAvailableState } from "@/components/shared/not-available-state";
import { PageHeader } from "@/components/shared/page-header";
import { PendingButton } from "@/components/shared/pending-button";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Collapsible, CollapsibleContent, CollapsibleTrigger } from "@/components/ui/collapsible";
import { Skeleton } from "@/components/ui/skeleton";
import { Table, TableBody, TableCell, TableFooter, TableHead, TableRow } from "@/components/ui/table";
import { useActiveCompany, useCan, useIsOwner } from "@/lib/account/active-company-context";
import { errorMessage } from "@/lib/api/api-error";
import { MINUS_SIGN, formatCalendarDate, formatMoney, formatTime } from "@/lib/formatters";
import { GRAMS_PER_KG, formatQuantity } from "@/lib/units";
import { cn } from "@/lib/utils";

import { useReceivingCapacity, type ReceivingCapacity } from "../api/receiving-capacity";
import { isForbidden } from "../lib/page-errors";
import { COMMERCIAL_PATHS, FINANCE_PATHS } from "../lib/paths";
import { TextLink } from "@/components/shared/text-link";
import { ALL_HARVESTS_PARAM } from "@/lib/default-harvest";

export const RECEIVING_CAPACITY_TEXTS = {
  title: "Capacidade de recebimento",
  description: "Quantas sacas você ainda pode receber de terceiros com o dinheiro que tem e vai receber.",
  refresh: "Atualizar",
  refreshing: "Atualizando…",
  alarmTitle: "SEM CAIXA — NÃO RECEBA",
  riskTitle: "RISCO — você paga antes de receber",
  figure: "Você ainda pode receber",
  notComputed: "Não calculado",
  noBoardPrice: "Nenhum grão tem lousa em vigor. Lance a lousa de um grão para ver as sacas.",
  newBoardPrice: "Lançar lousa",
  account: "A conta",
  caption: "Cálculo da capacidade de recebimento",
  oncePerReal:
    "Cada real aparece uma vez: no contrato de venda até a entrega, na conta a receber até o pagamento, depois no caixa. O grão de um produtor é dele até a compra; depois, conta a pagar; depois, sai do caixa.",
  terms: "Prazos de pagamento",
  termsNotSet: "Informe os prazos de pagamento nas configurações do financeiro.",
  termsButton: "Informar os prazos",
  termsCount: "Contando a partir de amanhã, de segunda a sexta, sem os feriados nacionais.",
  termsOnly: "Os prazos só servem para esta folga. Eles não mudam o vencimento das contas.",
  house: "Quem é da casa",
  houseLine: "O grão deles e o da companhia não contam como de terceiros.",
  changeShareholders: "Mudar os sócios",
  noShareholderTitle: "Nenhum sócio informado",
  noShareholderText:
    "Todo o grão guardado para outras pessoas conta como de terceiros. Se há sócios que guardam grão aqui, informe quem são para o grão deles não entrar na conta como dívida.",
  addShareholders: "Informar os sócios",
  removedPartner: "Parceiro removido",
  ignores: "O que esta conta não considera",
  refreshFailed: "Não foi possível atualizar",
  retry: "Tentar de novo",
  nowNoCash: "Atenção: agora a capacidade está abaixo de zero. SEM CAIXA — NÃO RECEBA.",
  backPositive: "A capacidade voltou a ser positiva.",
  riskGone: "O risco de prazo acabou: a companhia já não paga o produtor antes de receber.",
};

const IGNORED = [
  "O espaço livre nos silos e se o grão vendido está mesmo no silo.",
  "Outras entradas e saídas de dinheiro: fretes, compras de insumos, impostos retidos (que a companhia deve ao governo), comissões, taxas de secagem e contas lançadas à mão.",
  "Feriados estaduais e municipais: os prazos pulam só os feriados nacionais (inclusive Carnaval, Sexta-feira Santa e Corpus Christi).",
  "As entregas lançadas antes da regra do peso final contam pelo peso líquido até serem desfeitas e lançadas de novo.",
  "O painel avisa, mas não impede nada: a balança continua recebendo.",
];

const SHAREHOLDERS_HREF = `${FINANCE_PATHS.settings}#socios`;
const TERMS_HREF = `${FINANCE_PATHS.settings}#prazos`;
const NOT_COMPUTED_HIDDEN = "não calculado";

export function businessDaysText(days: number): string {
  const sign = days < 0 ? MINUS_SIGN : "";
  const size = Math.abs(days);
  return `${sign}${size} ${size <= 1 ? "dia útil" : "dias úteis"}`;
}

function wholeKg(grams: number): string {
  const kilos = Math.round(Math.abs(grams) / GRAMS_PER_KG) * GRAMS_PER_KG;
  return formatQuantity(grams < 0 ? -kilos : kilos, "kg");
}

function sacksAndKg(grams: number): string {
  return `${formatQuantity(grams, "sc")} · ${wholeKg(grams)}`;
}

function MaybeLink({ href, children }: { href: string | null; children: ReactNode }) {
  return href ? <TextLink href={href} className="max-md:inline-flex max-md:min-h-11 max-md:items-center">{children}</TextLink> : <>{children}</>;
}

function Alarms({ data }: { data: ReceivingCapacity }) {
  return (
    <>
      {data.no_cash && data.capacity !== null ? (
        <Alert role="alert" className="border-destructive bg-destructive text-destructive-foreground">
          <OctagonX aria-hidden="true" className="size-6" />
          <AlertTitle>
            <h2 className="text-xl font-bold sm:text-2xl">{RECEIVING_CAPACITY_TEXTS.alarmTitle}</h2>
          </AlertTitle>
          <AlertDescription className="text-base text-destructive-foreground">
            <span className="max-sm:hidden">
              O dinheiro que a companhia tem e vai receber não cobre o grão de terceiros.{" "}
            </span>
            {`Faltam ${formatMoney(-data.capacity)}.`}
          </AlertDescription>
        </Alert>
      ) : null}
      {data.terms?.risk ? (
        <Alert variant="warning" role="status">
          <TriangleAlert aria-hidden="true" />
          <AlertTitle>
            <h2 className="text-lg font-semibold">{RECEIVING_CAPACITY_TEXTS.riskTitle}</h2>
          </AlertTitle>
          <AlertDescription>
            {`Pelos prazos que você informou, a companhia paga o produtor antes de o comprador pagar a ela. Folga: ${businessDaysText(data.terms.slack_days)}.`}
          </AlertDescription>
        </Alert>
      ) : null}
    </>
  );
}

function BoardPriceButton() {
  const canCreate = useCan("board_price:create");
  if (!canCreate) return null;
  return (
    <Button asChild variant="outline" className="max-md:h-11">
      <Link href={COMMERCIAL_PATHS.boardPrices}>{RECEIVING_CAPACITY_TEXTS.newBoardPrice}</Link>
    </Button>
  );
}

function Figure({ data }: { data: ReceivingCapacity }) {
  const canReadBoardPrices = useCan("board_price:read");
  const canCreateBoardPrice = useCan("board_price:create");
  const rows = data.per_product ?? [];
  const first = rows[0];
  return (
    <section aria-labelledby="capacidade" className="flex flex-col gap-2">
      <h2 id="capacidade" className="font-semibold">
        {RECEIVING_CAPACITY_TEXTS.figure}
      </h2>
      {data.capacity === null ? (
        <p className="inline-flex items-center gap-2 text-3xl font-semibold text-muted-foreground">
          <CircleHelp aria-hidden="true" className="size-7" />
          {RECEIVING_CAPACITY_TEXTS.notComputed}
        </p>
      ) : (
        <p className="text-3xl font-semibold">
          <Money value={data.capacity} />
        </p>
      )}
      {data.missing_board_prices.map((missing) => (
        <Alert key={missing.product_id} variant="warning" role="status">
          <TriangleAlert aria-hidden="true" />
          <AlertDescription className="flex flex-col items-start gap-3">
            <p>{`Não há lousa de ${missing.product_name ?? "um produto"} em vigor. Cadastre a lousa para calcular.`}</p>
            <BoardPriceButton />
          </AlertDescription>
        </Alert>
      ))}
      {data.capacity !== null && rows.length === 0 && data.missing_board_prices.length === 0 ? (
        <p className="flex flex-wrap items-center gap-x-3 text-sm text-muted-foreground">
          {RECEIVING_CAPACITY_TEXTS.noBoardPrice}
          {canCreateBoardPrice ? (
            <TextLink href={COMMERCIAL_PATHS.boardPrices} className="max-md:inline-flex max-md:min-h-11 max-md:items-center">
              {RECEIVING_CAPACITY_TEXTS.newBoardPrice}
            </TextLink>
          ) : null}
        </p>
      ) : null}
      {first ? (
        <>
          <p className="text-sm text-muted-foreground">
            {rows.length > 1
              ? "Em sacas, pela lousa de cada grão (não some as linhas):"
              : `Em sacas, pela lousa de ${first.product_name ?? "grão"}:`}
          </p>
          <ul className="flex flex-col gap-1">
            {rows.map((row) => (
              <li
                key={row.product_id}
                className="flex flex-wrap items-baseline justify-between gap-x-4 gap-y-0.5 tabular-nums"
              >
                <span>
                  <span className="mr-3">{row.product_name ?? "Produto"}</span>
                  <span className={cn(row.quantity < 0 && "text-destructive")}>{sacksAndKg(row.quantity)}</span>
                </span>
                <span className="text-sm text-muted-foreground">
                  <MaybeLink href={canReadBoardPrices ? COMMERCIAL_PATHS.boardPrices : null}>lousa</MaybeLink>{" "}
                  {`${formatMoney(row.price_per_sack)} / sc`}
                </span>
              </li>
            ))}
          </ul>
        </>
      ) : null}
    </section>
  );
}

function MainRow({
  sign,
  label,
  help,
  value,
}: {
  sign: "+" | "−";
  label: ReactNode;
  help: string;
  value: ReactNode;
}) {
  return (
    <TableRow className="hover:bg-transparent">
      <TableCell aria-hidden="true" className="w-6 px-2 align-top text-muted-foreground">
        {sign}
      </TableCell>
      <TableHead scope="row" className="h-auto px-2 py-2 align-top font-medium whitespace-normal">
        <span className="sr-only">{sign === "+" ? "Soma:" : "Subtrai:"}</span> {label}{" "}
        <span className="block text-sm font-normal text-muted-foreground">{help}</span>
      </TableHead>
      <TableCell className="px-2 text-right align-top font-medium">{value}</TableCell>
    </TableRow>
  );
}

function DetailRow({ label, value }: { label: ReactNode; value: ReactNode }) {
  return (
    <TableRow className="text-muted-foreground hover:bg-transparent">
      <TableCell className="px-2" />
      <TableHead scope="row" className="h-auto py-1 pl-6 font-normal whitespace-normal text-muted-foreground">
        {label}
      </TableHead>
      <TableCell className="px-2 py-1 text-right">{value}</TableCell>
    </TableRow>
  );
}

function thirdPartyTotal(data: ReceivingCapacity): number | null {
  let total = 0;
  for (const row of data.third_party) {
    if (row.value === null) return null;
    total += row.value;
  }
  return total;
}

function Account({ data }: { data: ReceivingCapacity }) {
  const canReadAccounts = useCan("account:read");
  const canReadTitles = useCan("title:read");
  const canReadContracts = useCan("contract:read");
  const canReadBalances = useCan("stock_balance:read");
  const accountsHref = canReadAccounts ? FINANCE_PATHS.accounts : null;
  const notComputed = (value: number | null) => <Money value={value} emptyText={NOT_COMPUTED_HIDDEN} />;
  return (
    <section aria-labelledby="a-conta" className="flex min-w-0 flex-col gap-3">
      <h2 id="a-conta" className="text-lg font-semibold">
        {RECEIVING_CAPACITY_TEXTS.account}
      </h2>
      <div className="rounded-lg border">
        <Table className="tabular-nums">
          <caption className="sr-only">{RECEIVING_CAPACITY_TEXTS.caption}</caption>
          <TableBody>
            <MainRow
              sign="+"
              label={<MaybeLink href={accountsHref}>Caixa</MaybeLink>}
              help="O saldo de todas as contas bancárias, de caixa e de cartão."
              value={<Money value={data.cash} />}
            />
            {data.accounts.map((account) => (
              <DetailRow
                key={account.account_id}
                label={<MaybeLink href={accountsHref}>{account.account_name}</MaybeLink>}
                value={<Money value={account.balance} />}
              />
            ))}
            <MainRow
              sign="+"
              label="A receber"
              help="O que os compradores devem e o que os contratos de venda ainda vão render."
              value={<Money value={data.receivable} />}
            />
            <DetailRow
              label={
                <MaybeLink href={canReadTitles ? FINANCE_PATHS.receivables : null}>Vendas a receber</MaybeLink>
              }
              value={<Money value={data.receivable_titles} />}
            />
            <DetailRow
              label={
                <MaybeLink href={canReadContracts ? `${COMMERCIAL_PATHS.contracts}?tipo=sale&situacao=open` : null}>
                  Contratos de venda a entregar
                </MaybeLink>
              }
              value={<Money value={data.contracts_to_deliver} />}
            />
            <MainRow
              sign="−"
              label={<MaybeLink href={canReadTitles ? FINANCE_PATHS.payables : null}>A pagar a produtores</MaybeLink>}
              help="O que a companhia deve aos produtores pelas compras; compra sem preço entra pela lousa de hoje."
              value={notComputed(data.producer_payables)}
            />
            <DetailRow label="Contas a pagar de compras" value={<Money value={data.producer_payable_titles} />} />
            <DetailRow label="Compras sem preço" value={notComputed(data.pending_purchases_value)} />
            <MainRow
              sign="−"
              label="Grão de terceiros"
              help="O grão que os produtores guardam aqui, valorizado pela lousa de hoje, como se todos vendessem agora. De todas as safras e sem safra."
              value={notComputed(thirdPartyTotal(data))}
            />
            {data.third_party.map((row) => (
              <DetailRow
                key={row.product_id}
                label={
                  <>
                    <MaybeLink href={canReadBalances ? `/estoque/saldos?produto=${row.product_id}&safra=${ALL_HARVESTS_PARAM}` : null}>
                      {row.product_name ?? "Produto"}
                    </MaybeLink>{" "}
                    {row.price_per_sack === null
                      ? `${formatQuantity(row.quantity, "sc")}, sem lousa`
                      : `${formatQuantity(row.quantity, "sc")} × ${formatMoney(row.price_per_sack)} / sc`}
                  </>
                }
                value={row.value === null ? "sem lousa" : <Money value={row.value} />}
              />
            ))}
          </TableBody>
          <TableFooter>
            <TableRow className="hover:bg-transparent">
              <TableCell aria-hidden="true" className="px-2 align-top">
                =
              </TableCell>
              <TableHead scope="row" className="h-auto px-2 py-2 font-bold whitespace-normal">
                {RECEIVING_CAPACITY_TEXTS.figure}
              </TableHead>
              <TableCell className="px-2 text-right font-bold">{notComputed(data.capacity)}</TableCell>
            </TableRow>
          </TableFooter>
        </Table>
      </div>
      <p className="max-w-prose text-sm text-muted-foreground">{RECEIVING_CAPACITY_TEXTS.oncePerReal}</p>
    </section>
  );
}

function Terms({ data }: { data: ReceivingCapacity }) {
  const isOwner = useIsOwner();
  const terms = data.terms;
  return (
    <section aria-labelledby="prazos" className="flex flex-col gap-2">
      <h2 id="prazos" className="text-lg font-semibold">
        {RECEIVING_CAPACITY_TEXTS.terms}
      </h2>
      {terms === null ? (
        <>
          <p>{RECEIVING_CAPACITY_TEXTS.termsNotSet}</p>
          {isOwner ? (
            <Button asChild variant="outline" className="self-start max-md:h-11">
              <Link href={TERMS_HREF}>{RECEIVING_CAPACITY_TEXTS.termsButton}</Link>
            </Button>
          ) : null}
        </>
      ) : (
        <>
          <p className="tabular-nums">
            {`O comprador paga em ${formatCalendarDate(terms.buyer_pays_on)} (${businessDaysText(terms.buyer_days)})`}
          </p>
          <p className="tabular-nums">
            {`Você paga o produtor em ${formatCalendarDate(terms.producer_paid_on)} (${businessDaysText(terms.producer_days)})`}
          </p>
          <p className={cn("tabular-nums", terms.slack_days < 0 && "text-destructive")}>
            {`Folga: ${businessDaysText(terms.slack_days)}`}
          </p>
          <p className="text-sm text-muted-foreground">{RECEIVING_CAPACITY_TEXTS.termsCount}</p>
        </>
      )}
      <p className="text-sm text-muted-foreground">{RECEIVING_CAPACITY_TEXTS.termsOnly}</p>
    </section>
  );
}

function House({ data }: { data: ReceivingCapacity }) {
  const isOwner = useIsOwner();
  return (
    <section aria-labelledby="quem-e-da-casa" className="flex flex-col gap-2">
      <h2 id="quem-e-da-casa" className="text-lg font-semibold">
        {RECEIVING_CAPACITY_TEXTS.house}
      </h2>
      {data.shareholders.length === 0 ? (
        <Alert variant="info" role="status">
          <Info aria-hidden="true" />
          <AlertTitle>{RECEIVING_CAPACITY_TEXTS.noShareholderTitle}</AlertTitle>
          <AlertDescription className="flex flex-col items-start gap-3">
            <p>{RECEIVING_CAPACITY_TEXTS.noShareholderText}</p>
            {isOwner ? (
              <Button asChild variant="outline" className="text-foreground max-md:h-11">
                <Link href={SHAREHOLDERS_HREF}>{RECEIVING_CAPACITY_TEXTS.addShareholders}</Link>
              </Button>
            ) : null}
          </AlertDescription>
        </Alert>
      ) : (
        <>
          <p>
            {"Sócios: "}
            {data.shareholders.map((shareholder, index) => (
              <span key={shareholder.partner_id}>
                {index > 0 ? ", " : null}
                {shareholder.partner_name ?? (
                  <span className="text-muted-foreground">{RECEIVING_CAPACITY_TEXTS.removedPartner}</span>
                )}
              </span>
            ))}
            .
          </p>
          <p className="flex flex-wrap items-center gap-x-3">
            {RECEIVING_CAPACITY_TEXTS.houseLine}
            {isOwner ? (
              <TextLink href={SHAREHOLDERS_HREF} className="max-md:inline-flex max-md:min-h-11 max-md:items-center">
                {RECEIVING_CAPACITY_TEXTS.changeShareholders}
              </TextLink>
            ) : null}
          </p>
        </>
      )}
    </section>
  );
}

function Ignored() {
  return (
    <Collapsible>
      <CollapsibleTrigger asChild>
        <Button type="button" variant="ghost" className="group -ml-3 max-md:h-11">
          {RECEIVING_CAPACITY_TEXTS.ignores}
          <ChevronDown aria-hidden="true" className="transition-transform group-data-[state=open]:rotate-180 motion-reduce:transition-none" />
        </Button>
      </CollapsibleTrigger>
      <CollapsibleContent>
        <ul className="mt-2 flex list-disc flex-col gap-1 pl-5 text-sm text-muted-foreground">
          {IGNORED.map((item) => (
            <li key={item}>{item}</li>
          ))}
        </ul>
      </CollapsibleContent>
    </Collapsible>
  );
}

function CapacitySkeleton() {
  return (
    <div role="status" aria-busy="true" className="flex flex-col gap-4">
      <span className="sr-only">Carregando…</span>
      <Skeleton className="h-10 w-64 max-w-full" />
      {[0, 1, 2].map((index) => (
        <Skeleton key={index} className="h-5 w-full max-w-md" />
      ))}
      <Skeleton className="h-80" />
    </div>
  );
}

function ReceivingCapacityPanel() {
  const capacity = useReceivingCapacity();
  const [lastNoCash, setLastNoCash] = useState<boolean | null>(null);
  const [change, setChange] = useState("");
  const data = capacity.data;
  const noCash = data?.no_cash ?? null;
  const [lastRisk, setLastRisk] = useState<boolean | null>(null);
  const risk = data ? Boolean(data.terms?.risk) : null;

  const changes: string[] = [];
  if (data && noCash !== null && noCash !== lastNoCash) {
    setLastNoCash(noCash);
    if (lastNoCash !== null) changes.push(noCash ? RECEIVING_CAPACITY_TEXTS.nowNoCash : RECEIVING_CAPACITY_TEXTS.backPositive);
  }

  if (risk !== null && risk !== lastRisk) {
    setLastRisk(risk);
    if (lastRisk === true && !risk) changes.push(RECEIVING_CAPACITY_TEXTS.riskGone);
  }
  if (changes.length > 0) setChange(changes.join(" "));

  if (isForbidden(capacity.error)) return <ForbiddenState />;

  const updatedAt = data ? formatTime(new Date(capacity.dataUpdatedAt).toISOString()) : null;
  const busy = capacity.isFetching && data !== undefined;

  let content: ReactNode;
  if (!data) {
    content = capacity.isPending ? (
      <CapacitySkeleton />
    ) : (
      <ErrorAlert message={errorMessage(capacity.error)} onRetry={() => void capacity.refetch()} />
    );
  } else {
    content = (
      <div aria-busy={busy || undefined} className="flex flex-col gap-8">
        {capacity.isRefetchError ? (
          <Alert variant="warning" role="status">
            <TriangleAlert aria-hidden="true" />
            <AlertTitle>{RECEIVING_CAPACITY_TEXTS.refreshFailed}</AlertTitle>
            <AlertDescription className="flex flex-col items-start gap-3">
              <p>{`Os números abaixo são de ${updatedAt}. Confira a internet e tente de novo.`}</p>
              <Button type="button" variant="outline" className="text-foreground max-md:h-11" onClick={() => void capacity.refetch()}>
                {RECEIVING_CAPACITY_TEXTS.retry}
              </Button>
            </AlertDescription>
          </Alert>
        ) : null}
        <div className={cn("flex flex-col gap-8", busy && "opacity-60")}>
          <Alarms data={data} />
          <Figure data={data} />
          <div className="grid gap-8 lg:grid-cols-[minmax(0,2fr)_minmax(0,1fr)]">
            <Account data={data} />
            <div className="flex flex-col gap-8">
              <Terms data={data} />
              <House data={data} />
            </div>
          </div>
          <Ignored />
        </div>
      </div>
    );
  }

  return (
    <div className="mx-auto flex w-full max-w-5xl flex-col">
      <PageHeader
        title={RECEIVING_CAPACITY_TEXTS.title}
        description={<span className="max-sm:hidden">{RECEIVING_CAPACITY_TEXTS.description}</span>}
      />
      <p role="status" className="sr-only">
        {change}
      </p>
      {data ? (
        <div className="mb-6 flex items-center gap-3 sm:justify-end">
          <span className="text-sm text-muted-foreground">{`Atualizado às ${updatedAt}`}</span>
          <PendingButton
            type="button"
            variant="outline"
            size="sm"
            className="max-md:h-11"
            pending={capacity.isFetching}
            pendingLabel={RECEIVING_CAPACITY_TEXTS.refreshing}
            onClick={() => void capacity.refetch()}
          >
            {RECEIVING_CAPACITY_TEXTS.refresh}
          </PendingButton>
        </div>
      ) : null}
      {content}
    </div>
  );
}

export function ReceivingCapacityPage() {
  const kind = useActiveCompany()?.company.kind;
  const canRead = useCan("receiving_capacity:read");
  if (kind !== "grain_merchant") return <NotAvailableState />;
  return canRead ? <ReceivingCapacityPanel /> : <ForbiddenState />;
}
