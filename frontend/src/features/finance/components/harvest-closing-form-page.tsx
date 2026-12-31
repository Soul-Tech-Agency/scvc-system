"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { CircleAlert, CircleCheck, Info, Sprout, TriangleAlert } from "lucide-react";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { parseAsString, useQueryState } from "nuqs";
import { useEffect, useId, useRef, useState, type ReactNode } from "react";
import { Controller, useForm, useWatch, type Control } from "react-hook-form";

import { DocumentTitle } from "@/components/shared/document-title";
import { EmptyState } from "@/components/shared/empty-state";
import { ErrorAlert } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { FormField } from "@/components/shared/form-field";
import { DateTime, Money, Quantity } from "@/components/shared/formatted-values";
import { WITHOUT_HARVEST_LABEL } from "@/components/shared/harvest-select";
import { MoneyInput } from "@/components/shared/money-input";
import { PageBreadcrumb } from "@/components/shared/page-breadcrumb";
import { PageHeader } from "@/components/shared/page-header";
import { PendingButton } from "@/components/shared/pending-button";
import { RadioField } from "@/components/shared/radio-field";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import {
  AlertDialog,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
} from "@/components/ui/alert-dialog";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Label } from "@/components/ui/label";
import { Skeleton } from "@/components/ui/skeleton";
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { useActiveCompany, useCan, useIsOwner } from "@/lib/account/active-company-context";
import { errorMessage, isApiError, isHandledByTheShell, isNetworkError } from "@/lib/api/api-error";
import { EMPTY_VALUE, formatCalendarDate, formatDate, formatMoney, toCalendarDate } from "@/lib/formatters";
import { notify } from "@/lib/notify";
import { harvestText } from "@/lib/records/harvests";
import { SCALE_REVIEW_HREF } from "@/lib/records/scale-review-summary";
import { TICKETS_PATH } from "@/lib/routes";
import { showAboveBar } from "@/lib/show-above-bar";
import { formatQuantity } from "@/lib/units";
import { useMediaQuery } from "@/lib/use-media-query";
import { useReturnFocus } from "@/lib/use-return-focus";

import {
  useCloseHarvest,
  useHarvestClosingPreview,
  useHarvestClosings,
  type CloseHarvestBody,
  type HarvestClosingPreview,
  type PreviewProduct,
} from "../api/harvest-closings";
import { isForbidden, isNotFound } from "../lib/page-errors";
import {
  COMMERCIAL_PATHS,
  HARVESTS_PATH,
  harvestClosingPath,
  harvestPath,
  newMovementPath,
  ticketPath,
} from "../lib/paths";
import { useCanAll } from "../lib/use-can-all";
import { usePoliteText } from "../lib/use-polite-text";
import {
  awaitsChoice,
  beyondStock,
  closingDefaults,
  harvestClosingSchema,
  includedQuantity,
  missingOf,
  NO_INPUT,
  priceIssue,
  surplusOf,
  type HarvestClosingFormInput,
} from "../schemas/harvest-closing-schema";
import { HarvestProductFigures, unpricedListPath } from "./harvest-product-figures";
import { TextLink } from "@/components/shared/text-link";
import { valueOf } from "@/lib/grain-value";

const CLOSED_HARVEST_REFUSES =
  "Compras, retiradas e tickets digitados à mão, e o estorno de uma compra ou de um movimento digitado à mão, são recusados até um dono reabrir a safra. Vendas e tickets da balança continuam sendo aceitos.";

export const HARVEST_CLOSING_FORM_TEXTS = {
  title: "Fechar safra",
  harvests: "Safras",
  intro: `O fechamento guarda a posição da safra como ela está agora, e o que foi guardado não muda. ${CLOSED_HARVEST_REFUSES}`,
  loadsExplanation:
    "As cargas abaixo saíram do estoque da companhia e o estoque recusou por falta de saldo. Se a entrada do grão ainda não está no sistema, registre-a antes de fechar. Se a carga é de outra safra ou foi pesada errado, tire-a da lista.",
  noRefusedLoads: "Nenhuma carga da companhia foi recusada por falta de saldo.",
  negativeStock:
    "O estoque da companhia está negativo nesta safra: saiu mais grão do que entrou. Se a entrada do grão ainda não está no sistema, registre-a antes de fechar.",
  noneIncluded: "Nenhuma carga incluída.",
  choiceHelp: "Saiu mais grão do que o estoque tinha. Escolha o que fazer com ele neste fechamento.",
  chooseSurplus: "Sobra técnica",
  chooseSurplusHelp:
    "Entra na sobra e no resultado da safra, ao preço da sobra. O saldo do estoque da companhia volta para 0,00 sc.",
  chooseSurplusOwner: "Só o dono pode escolher: ela entra no resultado da safra sem entrada de dinheiro nem de grão.",
  chooseEntry: "Cobrir com entrada",
  chooseEntryLoads:
    "Não entra na sobra nem no resultado. As cargas continuam recusadas e sem venda até alguém relançar os tickets. Lance antes a entrada que faltou, senão o estoque da companhia fica negativo.",
  chooseEntryNegative:
    "Não entra na sobra nem no resultado. O saldo continua negativo até você lançar a entrada que faltou.",
  missingHelp:
    "Você pode fechar assim: as cargas continuam recusadas e sem venda. Para elas virarem venda, registre a entrada que falta antes de fechar. Depois de fechar, registre a entrada e relance cada ticket; se a entrada for uma compra ou um ticket manual, ou se a carga for um ticket manual, um dono precisa reabrir a safra antes.",
  leftOut: "Deixadas de fora: continuam recusadas e sem venda.",
  outsideTitle: "Grão da companhia fora desta safra",
  outsideCorrect: "Registrar correção de safra",
  outsideEarlier:
    "A conta abaixo não usa este grão. Se ele saiu nesta safra, passe para ela antes de fechar: o que saiu além do estoque diminui.",
  outsideClosed: "Se a safra de origem já foi fechada, o fechamento dela vai aparecer como desatualizado.",
  outsideLater: "De safra que começou depois: não passe para esta, a não ser que as cargas sejam desse grão.",
  included: "Cargas incluídas",
  minusStock: "Menos o estoque da companhia na safra",
  plusNegative: "Mais o estoque negativo da companhia na safra",
  beyond: "Saiu além do estoque",
  price: "Preço da sobra",
  perSack: "por saca",
  priceHelp: "Entra no resultado do fechamento; o dinheiro de verdade vem das vendas das cargas.",
  surplusValue: "Valor da sobra",
  totalResult: "Resultado total",
  notComputed: "não calculado",
  carriedHelp: "Vem de um fechamento reaberto. Continua como está e não é lançada de novo; entra no resultado total.",
  newTab: "abre em outra aba",
  cancel: "Cancelar",
  submit: "Fechar safra",
  pending: "Fechando…",
  success: "Safra fechada.",
  successNoAccess: "Peça a quem pode ver os relatórios financeiros para abrir o fechamento.",
  viewClosing: "Ver o fechamento",
  viewHarvest: "Ver a safra",
  ticketsChanged: "As cargas propostas mudaram. A lista foi atualizada: confira e feche de novo.",
  stockChanged: "O estoque da safra mudou. Os números foram atualizados: confira e feche de novo.",
  network: "Sem conexão com o servidor. Confira a internet e tente de novo.",
  notFoundTitle: "Safra não encontrada",
  notFoundText: "Ela pode ter sido removida. Escolha outra safra.",
  backToHarvests: "Voltar para safras",
  emptyTitle: "Nada nesta safra ainda",
  emptyText: "Quando houver compras, vendas, contratos ou grão guardado nesta safra, você poderá fechá-la aqui.",
  reopenedTitle: "Esta safra já foi fechada e reaberta",
  reopenedText:
    "A sobra e as vendas do fechamento anterior continuam como estão e entram no resultado total como «Sobra já lançada». Este fechamento guarda os números de agora e inclui as cargas recusadas depois do anterior e as que ficaram sem entrada ou de fora. Confira a lista.",
  history: "Ver o histórico de fechamentos",
  accepted: CLOSED_HARVEST_REFUSES,
  reopenable:
    "Um dono pode reabrir a safra depois: o fechamento fica no histórico, e a sobra e as vendas das cargas continuam como estão.",
  noReversal: "O ajuste da sobra não tem estorno; se estiver errado, corrija com outro ajuste.",
  early: "Você está fechando antes do fim da safra.",
  kept: "A posição de agora fica guardada e não muda mais.",
};

const TWO_SACKS = 120_000;
const STACKED = "max-sm:block max-sm:[&_tbody]:block max-sm:[&_thead]:sr-only";

function sacks(grams: number): string {
  return formatQuantity(grams, "sc");
}

export function ticketCodes(codes: readonly string[]): string {
  if (codes.length > 3) return `${codes.slice(0, 3).join(", ")} e mais ${codes.length - 3}`;
  if (codes.length <= 1) return codes.join("");
  return `${codes.slice(0, -1).join(", ")} e ${codes[codes.length - 1]}`;
}

export function unpricedText(grams: number, kind: "sold" | "bought", productName: string | null = null): string {
  const word = kind === "sold" ? "vendida" : "comprada";
  const of = productName === null ? "" : ` de ${productName}`;
  return `${sacks(grams)}${of} ${grams < TWO_SACKS ? word : `${word}s`} sem preço`;
}

function codeOf(code: string | null): string {
  return code ?? EMPTY_VALUE;
}

type Totals = { gross: number | null; carried: number; surplus: number };

export function resultParts({ gross, carried, surplus }: Totals): string {
  const parts = [
    ...(gross !== null ? [`Resultado bruto ${formatMoney(gross)}`] : []),
    ...(carried > 0 ? [`Sobra já lançada ${formatMoney(carried)}`] : []),
    ...(surplus > 0 ? [`Sobra técnica ${formatMoney(surplus)}`] : []),
  ];
  return parts.join("  +  ");
}

function listed(names: readonly string[]): string {
  return new Intl.ListFormat("pt-BR", { type: "conjunction" }).format(names);
}

export function missingPriceText(names: readonly string[]): string {
  return `Falta o preço da sobra de ${listed(names)}.`;
}

export function missingChoiceText(names: readonly string[]): string {
  return `Falta escolher o que fazer com o grão que saiu além do estoque, de ${listed(names)}.`;
}

function NotComputed() {
  return (
    <>
      <span aria-hidden="true">{EMPTY_VALUE}</span>
      <span className="sr-only">{HARVEST_CLOSING_FORM_TEXTS.notComputed}</span>
    </>
  );
}

export function TotalResult({ totals, total, missing }: { totals: Totals; total: number | null; missing?: string | null }) {
  return (
    <section aria-labelledby="resultado-total" className="flex flex-col gap-1">
      <h2 id="resultado-total" className="text-lg font-semibold">
        {HARVEST_CLOSING_FORM_TEXTS.totalResult}
      </h2>
      <p className="text-3xl font-semibold tabular-nums">
        {total === null ? <NotComputed /> : <Money value={total} />}
      </p>
      {missing ? <p className="text-sm text-muted-foreground">{missing}</p> : null}
      {total !== null ? <p className="text-sm text-muted-foreground tabular-nums">{resultParts(totals)}</p> : null}
    </section>
  );
}

export function CarriedSurplus({ product, help }: { product: Pick<PreviewProduct, "carried_surplus_quantity" | "carried_surplus_value">; help: string }) {
  if (product.carried_surplus_quantity <= 0) return null;
  return (
    <div className="flex flex-col gap-1">
      <p className="tabular-nums">
        {`Sobra já lançada: ${sacks(product.carried_surplus_quantity)} (${formatQuantity(product.carried_surplus_quantity, "kg")}) · ${formatMoney(product.carried_surplus_value)}`}
      </p>
      <p className="text-sm text-muted-foreground">{help}</p>
    </div>
  );
}

type FormControl = Control<HarvestClosingFormInput, unknown, CloseHarvestBody>;

function LoadsTable({ product, control }: { product: PreviewProduct; control: FormControl }) {
  const canReadTickets = useCan("ticket:read");
  const isPhone = useMediaQuery("(max-width: 639px)", false);
  const allId = useId();
  const name = product.product_name ?? "Produto";
  const total = product.tickets.length;
  return (
    <Controller
      control={control}
      name={`products.${product.product_id}.included`}
      render={({ field }) => {
        const included = (field.value as string[] | undefined) ?? [];
        const toggle = (id: string, checked: boolean) =>
          field.onChange(checked ? [...included, id] : included.filter((value) => value !== id));
        const all = included.length === total;
        const includeAll = (
          <Checkbox
            id={allId}
            aria-label={`Incluir todas as cargas de ${name}`}
            checked={all ? true : included.length === 0 ? false : "indeterminate"}
            onCheckedChange={() => field.onChange(all ? [] : product.tickets.map((ticket) => ticket.ticket_id))}
          />
        );
        return (
          <div className="flex flex-col gap-2">
            <div className="surface">
              {isPhone ? (
                <div className="flex items-center gap-3 border-b py-2">
                  <span className="flex size-11 items-center justify-center">{includeAll}</span>
                  <Label htmlFor={allId} className="px-3 py-3">
                    Incluir todas as cargas
                  </Label>
                </div>
              ) : null}
              <Table className={STACKED}>
                <caption className="sr-only">{`Cargas recusadas por falta de saldo, de ${name}`}</caption>
                <TableHeader>
                  <TableRow className="hover:bg-transparent">
                    <TableHead scope="col" className="w-10 bg-muted px-3">
                      {isPhone ? "Incluir" : includeAll}
                    </TableHead>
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
                  </TableRow>
                </TableHeader>
                <TableBody>
                  {product.tickets.map((ticket) => {
                    const code = codeOf(ticket.ticket_scale_code);
                    return (
                      <TableRow key={ticket.ticket_id} className="hover:bg-transparent max-sm:grid max-sm:grid-cols-[auto_1fr] max-sm:gap-x-3 max-sm:py-2">
                        <TableCell className="px-3 max-sm:row-span-3 max-sm:flex max-sm:size-11 max-sm:items-center max-sm:justify-center">
                          <Checkbox
                            aria-label={`Incluir o ticket ${code}`}
                            checked={included.includes(ticket.ticket_id)}
                            onCheckedChange={(checked) => toggle(ticket.ticket_id, checked === true)}
                          />
                        </TableCell>
                        <TableCell className="px-3 font-medium max-sm:py-1">
                          {canReadTickets ? (
                            <a href={ticketPath(ticket.ticket_id)} target="_blank" rel="noopener" className="rounded-sm font-medium text-primary underline-offset-4 hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring">
                              <span className="sm:hidden">Ticket </span>
                              {code}
                              {" "}<span className="sr-only">{`(${HARVEST_CLOSING_FORM_TEXTS.newTab})`}</span>
                            </a>
                          ) : (
                            code
                          )}
                        </TableCell>
                        <TableCell className="px-3 max-sm:py-0 max-sm:text-sm">
                          <DateTime value={ticket.second_weighing_at} />
                        </TableCell>
                        <TableCell className="px-3 whitespace-normal max-sm:py-0 max-sm:text-sm">{ticket.customer_name ?? EMPTY_VALUE}</TableCell>
                        <TableCell className="px-3 text-right max-sm:col-start-2 max-sm:py-1">
                          <Quantity value={ticket.quantity} unit="sc" also="kg" layout="inline" />
                        </TableCell>
                      </TableRow>
                    );
                  })}
                </TableBody>
              </Table>
            </div>
            <p className="text-sm text-muted-foreground">
              {`${included.length} de ${total} ${total === 1 ? "carga incluída" : "cargas incluídas"}. As que você tirar continuam recusadas pelo estoque.`}
            </p>
          </div>
        );
      }}
    />
  );
}

function correctionPath(productId: string, harvestId: string | null): string {
  return `${newMovementPath("transfer")}&produto=${productId}&dono=companhia&safra=${harvestId ?? "sem-safra"}`;
}

function GrainOutside({ product, harvestName }: { product: PreviewProduct; harvestName: string }) {
  const canCorrect = useCanAll("movement:create", "product:read", "harvest:read");
  const places = (product.outside_stock ?? []).map((place) => ({
    ...place,
    name: place.harvest_name ?? WITHOUT_HARVEST_LABEL,
  }));
  const earlier = places.filter((place) => place.earlier);
  const later = places.filter((place) => !place.earlier);
  if (places.length === 0) return null;
  return (
    <Alert variant="warning" role="status">
      <TriangleAlert aria-hidden="true" />
      <AlertTitle>{HARVEST_CLOSING_FORM_TEXTS.outsideTitle}</AlertTitle>
      <AlertDescription className="flex flex-col gap-2 [&_p:not(:last-child)]:mb-0">
        {earlier.length > 0 ? (
          <>
            <ul>
              {earlier.map((place) => (
                <li key={place.harvest_id} className="flex flex-wrap items-center gap-x-3">
                  {`${place.name}: ${sacks(place.quantity)}`}
                  {canCorrect ? (
                    <a
                      href={correctionPath(product.product_id, place.harvest_id)}
                      target="_blank"
                      rel="noopener"
                      className="font-medium underline underline-offset-4 max-md:inline-flex max-md:min-h-11 max-md:items-center"
                    >
                      {HARVEST_CLOSING_FORM_TEXTS.outsideCorrect}
                      {" "}<span className="sr-only">{`(${place.name}, ${HARVEST_CLOSING_FORM_TEXTS.newTab})`}</span>
                    </a>
                  ) : null}
                </li>
              ))}
            </ul>
            <p>{HARVEST_CLOSING_FORM_TEXTS.outsideEarlier}</p>
            <p>
              {canCorrect
                ? `No movimento, escolha «Correção de dono ou safra» e, em «Para», a ${harvestText(harvestName)}. Passe no máximo o que saiu além do estoque e volte aqui: a conta se atualiza.`
                : `Peça a quem pode corrigir o estoque para passar este grão para a ${harvestText(harvestName)}.`}
            </p>
            {canCorrect && earlier.some((place) => place.harvest_id !== null) ? (
              <p>{HARVEST_CLOSING_FORM_TEXTS.outsideClosed}</p>
            ) : null}
          </>
        ) : null}
        {later.length > 0 ? (
          <>
            <ul>
              {later.map((place) => (
                <li key={place.harvest_id}>{`${place.name}: ${sacks(place.quantity)}`}</li>
              ))}
            </ul>
            <p>{HARVEST_CLOSING_FORM_TEXTS.outsideLater}</p>
          </>
        ) : null}
      </AlertDescription>
    </Alert>
  );
}

function SurplusSection({
  product,
  control,
  harvestName,
  harvestStart,
  onBackToBoard,
}: {
  product: PreviewProduct;
  control: FormControl;
  harvestName: string;
  harvestStart: string | null;
  onBackToBoard: () => void;
}) {
  const name = product.product_name ?? "Produto";
  const id = product.product_id;
  const isOwner = useIsOwner();
  const input = useWatch({ control, name: "products" })[id] ?? NO_INPUT;
  const { included, price } = input;
  const beyond = beyondStock(product, included);
  const surplus = surplusOf(product, input);
  const hasLoads = product.tickets.length > 0;
  const negative = product.company_stock < 0;
  const value = typeof price === "number" && price > 0 ? valueOf(surplus, price) : null;
  const polite = usePoliteText(`Saiu além do estoque, de ${name}: ${sacks(beyond)}.`);
  const board = product.price_per_sack;

  return (
    <section aria-labelledby={`sobra-${id}`} className="flex flex-col gap-4">
      <h3 id={`sobra-${id}`} className="font-semibold">{hasLoads || !negative ? `Cargas recusadas de ${name}` : `Estoque negativo de ${name}`}</h3>
      <CarriedSurplus product={product} help={HARVEST_CLOSING_FORM_TEXTS.carriedHelp} />
      {!hasLoads && !negative ? (
        <p>{HARVEST_CLOSING_FORM_TEXTS.noRefusedLoads}</p>
      ) : (
        <>
          <div className="flex flex-col gap-1">
            {hasLoads ? <p>{HARVEST_CLOSING_FORM_TEXTS.loadsExplanation}</p> : null}
            {negative ? <p>{HARVEST_CLOSING_FORM_TEXTS.negativeStock}</p> : null}
            {hasLoads && harvestStart ? (
              <p className="text-sm text-muted-foreground">
                {`Entram só cargas de saída do estoque da companhia, pesadas desde ${formatCalendarDate(harvestStart)} e recusadas por falta de saldo. Retiradas de produtores e de sócios, pesagens avulsas e tickets recusados por outro motivo não entram.`}
              </p>
            ) : null}
          </div>
          {hasLoads ? <LoadsTable product={product} control={control} /> : null}
          {beyond > 0 ? <GrainOutside product={product} harvestName={harvestName} /> : null}
          <dl className="flex flex-col gap-1 tabular-nums">
            {[
              [HARVEST_CLOSING_FORM_TEXTS.included, includedQuantity(product, included)],
              negative
                ? [HARVEST_CLOSING_FORM_TEXTS.plusNegative, -product.company_stock]
                : [HARVEST_CLOSING_FORM_TEXTS.minusStock, product.company_stock],
              [HARVEST_CLOSING_FORM_TEXTS.beyond, beyond],
            ].map(([label, grams]) => (
              <div key={label} className="flex items-baseline justify-between gap-3 last:font-semibold">
                <dt>{label}</dt>
                <dd>
                  <Quantity value={Number(grams)} unit="sc" also="kg" layout="inline" />
                </dd>
              </div>
            ))}
          </dl>
          <p role="status" className="sr-only">
            {polite}
          </p>
          {hasLoads && included.length === 0 ? <p>{HARVEST_CLOSING_FORM_TEXTS.noneIncluded}</p> : null}
          {included.length < product.tickets.length ? <p>{HARVEST_CLOSING_FORM_TEXTS.leftOut}</p> : null}
          {beyond > 0 ? (
            <RadioField
              control={control}
              name={`products.${id}.choice`}
              legend={`O que fazer com o grão de ${name} que saiu além do estoque?`}
              description={HARVEST_CLOSING_FORM_TEXTS.choiceHelp}
              options={[
                {
                  value: "technical_surplus",
                  label: HARVEST_CLOSING_FORM_TEXTS.chooseSurplus,
                  description: isOwner ? HARVEST_CLOSING_FORM_TEXTS.chooseSurplusHelp : HARVEST_CLOSING_FORM_TEXTS.chooseSurplusOwner,
                  disabled: !isOwner,
                },
                {
                  value: "missing_entry",
                  label: HARVEST_CLOSING_FORM_TEXTS.chooseEntry,
                  description:
                    included.length > 0 ? HARVEST_CLOSING_FORM_TEXTS.chooseEntryLoads : HARVEST_CLOSING_FORM_TEXTS.chooseEntryNegative,
                },
              ]}
            />
          ) : null}
          {missingOf(product, input) > 0 && included.length > 0 ? <p>{HARVEST_CLOSING_FORM_TEXTS.missingHelp}</p> : null}
          {surplus > 0 ? (
            <div className="flex flex-col gap-2">
              <FormField
                control={control}
                name={`products.${id}.price`}
                label={HARVEST_CLOSING_FORM_TEXTS.price}
                description={
                  board === null
                    ? `Não há lousa de ${name} em vigor. Digite o preço da sobra.`
                    : `Começa pela lousa de agora (${formatMoney(board)} / sc). ${HARVEST_CLOSING_FORM_TEXTS.priceHelp}`
                }
                render={({ field, controlProps }) => (
                  <MoneyInput
                    {...controlProps}
                    ref={field.ref}
                    name={field.name}
                    value={field.value}
                    onChange={field.onChange}
                    onBlur={field.onBlur}
                    suffix={HARVEST_CLOSING_FORM_TEXTS.perSack}
                    className="sm:max-w-56"
                  />
                )}
              />
              {board !== null && price !== board ? (
                <Button type="button" variant="link" className="h-auto self-start p-0 max-md:min-h-11" onClick={onBackToBoard}>
                  {`Voltar para a lousa (${formatMoney(board)})`}
                </Button>
              ) : null}
              <div className="flex items-baseline justify-between gap-3">
                <span>{HARVEST_CLOSING_FORM_TEXTS.surplusValue}</span>
                <span className="font-semibold tabular-nums">{value === null ? <NotComputed /> : formatMoney(value)}</span>
              </div>
            </div>
          ) : null}
        </>
      )}
    </section>
  );
}

function FormTotal({ preview, control }: { preview: HarvestClosingPreview; control: FormControl }) {
  const products = useWatch({ control, name: "products" });
  const grossKnown = preview.products.filter((product) => product.gross_result !== null);
  const gross = grossKnown.length > 0 ? grossKnown.reduce((sum, product) => sum + (product.gross_result ?? 0), 0) : null;
  const carried = preview.products.reduce((sum, product) => sum + product.carried_surplus_value, 0);
  const surplus = preview.products.reduce((sum, product) => {
    const input = products[product.product_id];
    if (!input || typeof input.price !== "number") return sum;
    return sum + valueOf(surplusOf(product, input), input.price);
  }, 0);
  const unpriced = preview.products.filter((product) => {
    const input = products[product.product_id];
    return input && surplusOf(product, input) > 0 && priceIssue(input.price) !== null;
  });
  const undecided = preview.products.filter((product) => {
    const input = products[product.product_id];
    return input && awaitsChoice(product, input);
  });
  const names = (list: readonly PreviewProduct[]) => list.map((product) => product.product_name ?? "Produto");
  const missing =
    [
      ...(undecided.length > 0 ? [missingChoiceText(names(undecided))] : []),
      ...(unpriced.length > 0 ? [missingPriceText(names(unpriced))] : []),
    ].join(" ") || null;
  const hasPart = gross !== null || carried > 0 || surplus > 0;
  const total = hasPart && missing === null ? (gross ?? 0) + carried + surplus : null;
  const waiting = missing === null ? "" : `Resultado total: ${HARVEST_CLOSING_FORM_TEXTS.notComputed}. ${missing}`;
  const polite = usePoliteText(total === null ? waiting : `Resultado total: ${formatMoney(total)}.`);
  return (
    <>
      <TotalResult totals={{ gross, carried, surplus }} total={total} missing={missing} />
      <p role="status" className="sr-only">
        {polite}
      </p>
    </>
  );
}

type Refusal = { kind: "closed" | "conflict" | "tickets" | "network"; message: string };

function confirmationLines(
  preview: HarvestClosingPreview,
  values: HarvestClosingFormInput,
  reopenedOn: string | null,
): { lines: string[]; withSurplus: boolean } {
  const lines: string[] = [];
  const carried = preview.products.some((product) => product.carried_surplus_quantity > 0);
  if (reopenedOn !== null || carried) {
    lines.push(
      `Este fechamento inclui as cargas recusadas depois do fechamento ${reopenedOn ? `de ${reopenedOn}` : "anterior"} e as que ficaram sem entrada ou de fora. A sobra já lançada continua como está e entra no resultado total.`,
    );
  }
  let withSurplus = false;
  for (const product of preview.products) {
    const input = values.products[product.product_id] ?? NO_INPUT;
    const included = input.included;
    const surplus = surplusOf(product, input);
    const name = product.product_name ?? "Produto";
    if (surplus > 0) {
      withSurplus = true;
      lines.push(`O estoque da companhia ganha ${sacks(surplus)} de ${name} (sobra técnica).`);
    }
    const missing = missingOf(product, input);
    const codes = product.tickets.filter((ticket) => included.includes(ticket.ticket_id)).map((ticket) => codeOf(ticket.ticket_scale_code));
    if (missing > 0 && codes.length === 0) {
      lines.push(`Falta entrada de ${sacks(missing)} de ${name}: o saldo da companhia continua negativo até você lançá-la.`);
    } else if (missing > 0) {
      lines.push(
        codes.length === 1
          ? `Falta entrada de ${sacks(missing)} de ${name}: o ticket ${codes[0]} continua recusado, sem venda, até alguém relançar.`
          : `Falta entrada de ${sacks(missing)} de ${name}: os tickets ${ticketCodes(codes)} continuam recusados, sem venda, até alguém relançar.`,
      );
    } else if (codes.length === 1) {
      lines.push(
        surplus > 0
          ? `O ticket ${codes[0]} volta para o estoque e vira venda para o comprador.`
          : `O ticket ${codes[0]} é lançado de novo e vira venda: o estoque da companhia já cobre essa carga.`,
      );
    } else if (codes.length > 1) {
      lines.push(
        surplus > 0
          ? `Os tickets ${ticketCodes(codes)} voltam para o estoque e viram vendas para os compradores.`
          : `Os tickets ${ticketCodes(codes)} são lançados de novo e viram vendas: o estoque da companhia já cobre essas cargas.`,
      );
    }
    const leftOut = product.tickets.filter((ticket) => !included.includes(ticket.ticket_id));
    if (leftOut.length > 0) {
      const left = ticketCodes(leftOut.map((ticket) => codeOf(ticket.ticket_scale_code)));
      lines.push(
        leftOut.length === 1
          ? `Deixado de fora, de ${name}: o ticket ${left} continua recusado e sem venda.`
          : `Deixados de fora, de ${name}: os tickets ${left} continuam recusados e sem venda.`,
      );
    }
    const named = preview.products.length > 1 ? name : null;
    if (product.sold_unpriced > 0) {
      lines.push(`O resultado fica parcial: há ${unpricedText(product.sold_unpriced, "sold", named)}.`);
    }
    if (product.bought_unpriced > 0) {
      lines.push(`O resultado fica parcial: há ${unpricedText(product.bought_unpriced, "bought", named)}.`);
    }
  }
  lines.push(HARVEST_CLOSING_FORM_TEXTS.accepted);
  lines.push(
    withSurplus ? `${HARVEST_CLOSING_FORM_TEXTS.reopenable} ${HARVEST_CLOSING_FORM_TEXTS.noReversal}` : HARVEST_CLOSING_FORM_TEXTS.reopenable,
  );
  return { lines, withSurplus };
}

function ConfirmClosing({
  open,
  preview,
  values,
  reopenedOn,
  closingId,
  canReadReports,
  canReadHarvests,
  onOpenChange,
  onConfirm,
  refusal,
  onCloseAutoFocus,
}: {
  open: boolean;
  preview: HarvestClosingPreview;
  values: HarvestClosingFormInput | null;
  reopenedOn: string | null;
  closingId: string | null;
  canReadReports: boolean;
  canReadHarvests: boolean;
  onOpenChange: (open: boolean) => void;
  onConfirm: () => Promise<void>;
  refusal: Refusal | null;
  onCloseAutoFocus: (event: Event) => void;
}) {
  const [pending, setPending] = useState(false);
  const returnFocus = useReturnFocus(onCloseAutoFocus);
  const name = preview.harvest_name ?? "";
  const today = toCalendarDate(new Date());
  const early = preview.harvest_ends_on !== null && today < preview.harvest_ends_on;
  const { lines } = values ? confirmationLines(preview, values, reopenedOn) : { lines: [] };
  const blocked = refusal !== null && refusal.kind !== "network";

  const confirm = async () => {
    if (pending) return;
    setPending(true);
    try {
      await onConfirm();
    } finally {
      setPending(false);
    }
  };

  return (
    <AlertDialog
      open={open}
      onOpenChange={(next) => {
        if (!pending) onOpenChange(next);
      }}
    >
      <AlertDialogContent
        onEscapeKeyDown={(event) => {
          if (pending) event.preventDefault();
        }}
        onOpenAutoFocus={returnFocus.onOpenAutoFocus}
        onCloseAutoFocus={returnFocus.onCloseAutoFocus}
      >
        <AlertDialogHeader>
          <AlertDialogTitle>
            {early && preview.harvest_ends_on
              ? `A safra termina em ${formatCalendarDate(preview.harvest_ends_on)}. Fechar mesmo assim?`
              : `Fechar a ${harvestText(name)}?`}
          </AlertDialogTitle>
          <AlertDialogDescription className="max-w-prose">
            {early ? HARVEST_CLOSING_FORM_TEXTS.early : HARVEST_CLOSING_FORM_TEXTS.kept}
          </AlertDialogDescription>
        </AlertDialogHeader>
        <ul className="ml-5 flex list-disc flex-col gap-1 text-sm">
          {lines.map((line) => (
            <li key={line}>{line}</li>
          ))}
        </ul>
        {refusal ? (
          <Alert variant={refusal.kind === "tickets" ? "warning" : "destructive"} role="alert">
            {refusal.kind === "tickets" ? <TriangleAlert aria-hidden="true" /> : <CircleAlert aria-hidden="true" />}
            <AlertDescription className="flex flex-col items-start gap-3">
              <p>{refusal.message}</p>
              {refusal.kind === "closed" && canReadReports && closingId ? (
                <Button asChild variant="outline" className="text-foreground">
                  <Link href={harvestClosingPath(closingId)}>{HARVEST_CLOSING_FORM_TEXTS.viewClosing}</Link>
                </Button>
              ) : null}
              {refusal.kind === "conflict" && canReadHarvests ? (
                <Button asChild variant="outline" className="text-foreground">
                  <Link href={harvestPath(preview.harvest_id)}>{HARVEST_CLOSING_FORM_TEXTS.viewHarvest}</Link>
                </Button>
              ) : null}
            </AlertDescription>
          </Alert>
        ) : null}
        <AlertDialogFooter>
          <AlertDialogCancel disabled={pending}>
            {HARVEST_CLOSING_FORM_TEXTS.cancel}
          </AlertDialogCancel>
          <PendingButton
            type="button"
            pending={pending}
            pendingLabel={HARVEST_CLOSING_FORM_TEXTS.pending}
            disabled={blocked}
            onClick={() => void confirm()}
          >
            {HARVEST_CLOSING_FORM_TEXTS.submit}
          </PendingButton>
        </AlertDialogFooter>
      </AlertDialogContent>
    </AlertDialog>
  );
}

function UnpricedWarning({ preview }: { preview: HarvestClosingPreview }) {
  const canReadPurchases = useCan("purchase:read");
  const canReadSales = useCan("sale:read");
  const lines: { key: string; text: string; label: string; href: string | null }[] = [];
  for (const product of preview.products) {
    const named = preview.products.length > 1 ? (product.product_name ?? "Produto") : null;
    if (product.sold_unpriced > 0) {
      lines.push({
        key: `${product.product_id}-sold`,
        text: `Há ${unpricedText(product.sold_unpriced, "sold", named)}: o resultado fica parcial.`,
        label: "Ver vendas sem preço",
        href: canReadSales ? unpricedListPath(COMMERCIAL_PATHS.sales, preview.harvest_id, product.product_id) : null,
      });
    }
    if (product.bought_unpriced > 0) {
      lines.push({
        key: `${product.product_id}-bought`,
        text: `Há ${unpricedText(product.bought_unpriced, "bought", named)}: o resultado fica parcial.`,
        label: "Ver compras sem preço",
        href: canReadPurchases ? unpricedListPath(COMMERCIAL_PATHS.purchases, preview.harvest_id, product.product_id) : null,
      });
    }
  }
  if (lines.length === 0) return null;
  return (
    <Alert variant="warning" role="status">
      <TriangleAlert aria-hidden="true" />
      <AlertDescription className="flex flex-col gap-2">
        {lines.map((line) => (
          <p key={line.key} className="flex flex-wrap items-center gap-x-3">
            {line.text}
            {line.href ? (
              <a href={line.href} target="_blank" rel="noopener" className="font-medium underline underline-offset-4 max-md:inline-flex max-md:min-h-11 max-md:items-center">
                {line.label}
                {" "}<span className="sr-only">{`(${HARVEST_CLOSING_FORM_TEXTS.newTab})`}</span>
              </a>
            ) : null}
          </p>
        ))}
      </AlertDescription>
    </Alert>
  );
}

function TicketsLeftOut({ count, one, many, href }: { count: number; one: string; many: string; href: string }) {
  const canReadTickets = useCan("ticket:read");
  if (!count) return null;
  return (
    <Alert variant="warning" role="status">
      <TriangleAlert aria-hidden="true" />
      <AlertDescription>
        <p className="flex flex-wrap items-center gap-x-3">
          {count === 1 ? `1 ${one}` : `${count} ${many}`}
          {canReadTickets ? (
            <a href={href} target="_blank" rel="noopener" className="font-medium underline underline-offset-4 max-md:inline-flex max-md:min-h-11 max-md:items-center">
              {count === 1 ? "Ver o ticket" : "Ver os tickets"}
              {" "}<span className="sr-only">{`(${HARVEST_CLOSING_FORM_TEXTS.newTab})`}</span>
            </a>
          ) : null}
        </p>
      </AlertDescription>
    </Alert>
  );
}

function ClosingForm({
  preview,
  onRefreshPreview,
  onClosedWithoutAccess,
}: {
  preview: HarvestClosingPreview;
  onRefreshPreview: () => Promise<HarvestClosingPreview | undefined>;
  onClosedWithoutAccess: () => void;
}) {
  const router = useRouter();
  const company = useActiveCompany();
  const canReadReports = useCan("finance_report:read");
  const canReadHarvests = useCan("harvest:read");
  const isMerchant = company?.company.kind === "grain_merchant";
  const close = useCloseHarvest();
  const closings = useHarvestClosings(preview.harvest_id, 1, { enabled: canReadReports });
  const [confirming, setConfirming] = useState<{ values: HarvestClosingFormInput; body: CloseHarvestBody } | null>(null);
  const [open, setOpen] = useState(false);
  const [refusal, setRefusal] = useState<Refusal | null>(null);
  const focusAfterClose = useRef<string | null>(null);
  const form = useForm<HarvestClosingFormInput, unknown, CloseHarvestBody>({
    resolver: zodResolver(harvestClosingSchema(preview)),
    defaultValues: closingDefaults(preview),
  });

  const latest = closings.data?.data[0];
  const reopenedBefore = canReadReports
    ? (closings.data?.meta.total ?? 0) > 0
    : preview.products.some((product) => product.carried_surplus_quantity > 0);
  const reopenedOn = reopenedBefore ? (latest ? formatDate(latest.closed_at) : null) : null;

  const openConfirmation = (body: CloseHarvestBody) => {
    setRefusal(null);
    setConfirming({ values: form.getValues(), body });
    setOpen(true);
  };

  const submitClosing = async () => {
    if (!confirming) return;
    setRefusal(null);
    try {
      const closing = await close.mutateAsync(confirming.body);
      notify.success(HARVEST_CLOSING_FORM_TEXTS.success);
      setOpen(false);
      if (canReadReports) router.push(harvestClosingPath(closing.id));
      else onClosedWithoutAccess();
    } catch (error) {
      if (isNetworkError(error)) {
        setRefusal({ kind: "network", message: HARVEST_CLOSING_FORM_TEXTS.network });
        return;
      }
      if (!isApiError(error) || isHandledByTheShell(error)) return;
      if (error.code === "harvest_already_closed") {
        setRefusal({ kind: "closed", message: error.message });
        void closings.refetch();
        return;
      }
      if (error.code === "conflict") {
        setRefusal({ kind: "conflict", message: error.message });
        return;
      }
      const priceMatch = error.code === "invalid" ? /^products\.(\d+)\.surplus_price_per_sack$/.exec(error.field ?? "") : null;
      const ticketsMatch = error.code === "invalid" ? /^products\.(\d+)\.excluded_ticket_ids/.exec(error.field ?? "") : null;
      const stockMoved = error.code === "invalid" && /^products(\.\d+\.beyond_stock)?$/.test(error.field ?? "");
      const productId = (priceMatch ?? ticketsMatch) ? confirming.body.products?.[Number((priceMatch ?? ticketsMatch)?.[1])]?.product_id : undefined;
      if (priceMatch && productId) {
        const path = `products.${productId}.price` as const;
        form.setError(path, { type: "server", message: error.message });
        focusAfterClose.current = path;
        setOpen(false);
        return;
      }
      if (ticketsMatch || stockMoved) {
        setRefusal({
          kind: "tickets",
          message: stockMoved ? HARVEST_CLOSING_FORM_TEXTS.stockChanged : HARVEST_CLOSING_FORM_TEXTS.ticketsChanged,
        });
        const prices = Object.fromEntries(
          Object.entries(form.getValues().products).map(([id, input]) => [id, input.price]),
        );
        const next = await onRefreshPreview();
        if (next) form.reset(closingDefaults(next, prices));
        return;
      }
      setOpen(false);
      notify.error(errorMessage(error));
    }
  };

  return (
    <>
      <form
        noValidate
        onSubmit={(event) => void form.handleSubmit(openConfirmation)(event)}
        onFocus={showAboveBar}
        className="flex flex-col gap-8 [&_*]:scroll-mt-header max-md:[&_*]:scroll-mb-24"
      >
        <Alert variant="info" role="status">
          <Info aria-hidden="true" />
          <AlertDescription>{HARVEST_CLOSING_FORM_TEXTS.intro}</AlertDescription>
        </Alert>
        {reopenedBefore ? (
          <Alert variant="info" role="status">
            <Info aria-hidden="true" />
            <AlertTitle>{HARVEST_CLOSING_FORM_TEXTS.reopenedTitle}</AlertTitle>
            <AlertDescription className="flex flex-col items-start gap-2">
              <p>{HARVEST_CLOSING_FORM_TEXTS.reopenedText}</p>
              {latest ? <TextLink href={harvestClosingPath(latest.id)}>{HARVEST_CLOSING_FORM_TEXTS.history}</TextLink> : null}
            </AlertDescription>
          </Alert>
        ) : null}
        <UnpricedWarning preview={preview} />
        <TicketsLeftOut
          count={preview.tickets_in_review}
          one="ticket ficou de fora: pode ser o refeito de um ticket excluído na balança que ainda não foi revisado."
          many="tickets ficaram de fora: podem ser os refeitos de tickets excluídos na balança que ainda não foram revisados."
          href={`${SCALE_REVIEW_HREF}?aba=mes-fechado`}
        />
        <TicketsLeftOut
          count={preview.tickets_awaiting_approval}
          one="ticket manual desta safra espera aprovação. Se você fechar agora, ele fica fora do fechamento e só pode ser aprovado se um dono reabrir a safra."
          many="tickets manuais desta safra esperam aprovação. Se você fechar agora, eles ficam fora do fechamento e só podem ser aprovados se um dono reabrir a safra."
          href={`${TICKETS_PATH}?situacao=esperando_aprovacao&periodo=todos`}
        />
        {preview.products.map((product) => (
          <div key={product.product_id} className="flex flex-col gap-8">
            <HarvestProductFigures
              product={product}
              harvestId={preview.harvest_id}
              harvestName={preview.harvest_name ?? ""}
              mode="preview"
            />
            {isMerchant || product.tickets.length > 0 || product.company_stock < 0 ? (
              <SurplusSection
                product={product}
                control={form.control}
                harvestName={preview.harvest_name ?? ""}
                harvestStart={preview.harvest_starts_on}
                onBackToBoard={() =>
                  form.setValue(`products.${product.product_id}.price`, product.price_per_sack, { shouldValidate: true, shouldDirty: true })
                }
              />
            ) : null}
          </div>
        ))}
        <FormTotal preview={preview} control={form.control} />
        <div data-bottom-actions className="flex flex-wrap gap-2 max-md:sticky max-md:bottom-0 max-md:z-10 max-md:-mx-4 max-md:border-t max-md:bg-background max-md:p-4 max-md:pb-[calc(1rem+env(safe-area-inset-bottom))] md:justify-end">
          <Button
            type="button"
            variant="outline"
            className="max-md:flex-1"
            onClick={() => (canReadHarvests ? router.push(harvestPath(preview.harvest_id)) : router.back())}
          >
            {HARVEST_CLOSING_FORM_TEXTS.cancel}
          </Button>
          <Button type="submit" className="max-md:flex-1">
            {HARVEST_CLOSING_FORM_TEXTS.submit}
          </Button>
        </div>
      </form>
      <ConfirmClosing
        open={open}
        preview={preview}
        values={confirming?.values ?? null}
        reopenedOn={reopenedOn}
        closingId={latest?.status === "closed" ? latest.id : null}
        canReadReports={canReadReports}
        canReadHarvests={canReadHarvests}
        onOpenChange={setOpen}
        onConfirm={submitClosing}
        refusal={refusal}
        onCloseAutoFocus={(event) => {
          const path = focusAfterClose.current;
          if (!path) return;
          focusAfterClose.current = null;
          event.preventDefault();
          form.setFocus(path as `products.${string}.price`);
        }}
      />
    </>
  );
}

function FormSkeleton() {
  return (
    <div role="status" aria-busy="true" className="flex flex-col gap-4">
      <span className="sr-only">Carregando…</span>
      <Skeleton className="h-16" />
      <Skeleton className="h-40" />
      <Skeleton className="h-28" />
      <Skeleton className="h-32" />
    </div>
  );
}

function AlreadyClosed({ message, harvestId }: { message: string; harvestId: string }) {
  const canReadReports = useCan("finance_report:read");
  const closings = useHarvestClosings(harvestId, 1, { enabled: canReadReports });
  const latest = closings.data?.data[0];
  return (
    <Alert variant="info" role="status">
      <Info aria-hidden="true" />
      <AlertDescription className="flex flex-col items-start gap-3">
        <p>{message}</p>
        {canReadReports && latest?.status === "closed" ? (
          <Button asChild variant="outline" className="text-foreground">
            <Link href={harvestClosingPath(latest.id)}>{HARVEST_CLOSING_FORM_TEXTS.viewClosing}</Link>
          </Button>
        ) : null}
      </AlertDescription>
    </Alert>
  );
}

function ClosingFormLoader({ harvestId }: { harvestId: string }) {
  const preview = useHarvestClosingPreview(harvestId);
  const canReadHarvests = useCan("harvest:read");
  const [closedWithoutAccess, setClosedWithoutAccess] = useState(false);
  const data = preview.data;

  if (preview.isLoadingError && isForbidden(preview.error)) return <ForbiddenState />;

  const name = data?.harvest_name ?? null;
  const title = name ? `${HARVEST_CLOSING_FORM_TEXTS.title} ${name}` : HARVEST_CLOSING_FORM_TEXTS.title;
  const breadcrumb = canReadHarvests ? (
    <PageBreadcrumb
      trail={[
        { label: HARVEST_CLOSING_FORM_TEXTS.harvests, href: HARVESTS_PATH },
        ...(name ? [{ label: name, href: harvestPath(harvestId) }] : []),
      ]}
      current={HARVEST_CLOSING_FORM_TEXTS.title}
    />
  ) : undefined;
  const period =
    data?.harvest_starts_on && data.harvest_ends_on
      ? `${formatCalendarDate(data.harvest_starts_on)} a ${formatCalendarDate(data.harvest_ends_on)}`
      : undefined;

  let content: ReactNode;
  if (closedWithoutAccess) {
    content = (
      <Alert variant="success" role="status">
        <CircleCheck aria-hidden="true" />
        <AlertTitle>{HARVEST_CLOSING_FORM_TEXTS.success}</AlertTitle>
        <AlertDescription>{HARVEST_CLOSING_FORM_TEXTS.successNoAccess}</AlertDescription>
      </Alert>
    );
  } else if (preview.isLoadingError && isNotFound(preview.error)) {
    content = (
      <div className="surface">
        <EmptyState
          icon={Sprout}
          title={HARVEST_CLOSING_FORM_TEXTS.notFoundTitle}
          description={HARVEST_CLOSING_FORM_TEXTS.notFoundText}
          action={
            <Button asChild variant="outline">
              <Link href={HARVESTS_PATH}>{HARVEST_CLOSING_FORM_TEXTS.backToHarvests}</Link>
            </Button>
          }
        />
      </div>
    );
  } else if (isApiError(preview.error) && preview.error.code === "harvest_already_closed") {
    content = <AlreadyClosed message={preview.error.message} harvestId={harvestId} />;
  } else if (data?.products.length === 0) {
    content = (
      <div className="surface">
        <EmptyState
          icon={Sprout}
          title={HARVEST_CLOSING_FORM_TEXTS.emptyTitle}
          description={HARVEST_CLOSING_FORM_TEXTS.emptyText}
        />
      </div>
    );
  } else if (data) {
    content = (
      <ClosingForm
        preview={data}
        onRefreshPreview={async () => {
          const { data: fresh, error } = await preview.refetch();
          return error ? undefined : fresh;
        }}
        onClosedWithoutAccess={() => setClosedWithoutAccess(true)}
      />
    );
  } else if (preview.isPending) {
    content = <FormSkeleton />;
  } else {
    content = <ErrorAlert message={errorMessage(preview.error)} onRetry={() => void preview.refetch()} />;
  }

  return (
    <div className="mx-auto flex w-full max-w-3xl flex-col">
      <DocumentTitle title={title} />
      <PageHeader title={title} description={period} breadcrumb={breadcrumb} />
      <div className="flex flex-col gap-8">{content}</div>
    </div>
  );
}

function RedirectToHarvests() {
  const router = useRouter();
  useEffect(() => {
    router.replace(HARVESTS_PATH);
  }, [router]);
  return null;
}

export function HarvestClosingFormPage() {
  const canClose = useCan("harvest_closing:create");
  const [harvestId] = useQueryState("safra", parseAsString);
  if (!canClose) return <ForbiddenState />;
  if (harvestId === null) return <RedirectToHarvests />;
  return <ClosingFormLoader key={harvestId} harvestId={harvestId} />;
}
