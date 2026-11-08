"use client";

import { useQuery } from "@tanstack/react-query";
import { ExternalLink, Info } from "lucide-react";
import { useId, type ReactNode } from "react";
import { useController, useWatch, type UseFormReturn } from "react-hook-form";

import { ErrorAlert } from "@/components/shared/error-state";
import { FieldErrorMessage } from "@/components/shared/form-field";
import { Money, Quantity } from "@/components/shared/formatted-values";
import { TextLink } from "@/components/shared/text-link";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Checkbox } from "@/components/ui/checkbox";
import { Skeleton } from "@/components/ui/skeleton";
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { useCan } from "@/lib/account/active-company-context";
import { formatCalendarDate, formatMoney } from "@/lib/formatters";
import { partnerQueryOptions } from "@/lib/records/partners";
import { useMediaQuery } from "@/lib/use-media-query";

import type { Contract } from "../api/contracts";
import { inputPurchaseListQueryOptions } from "../api/input-purchases";
import { barterQuantity } from "../lib/contracts";
import { OPERATION_PATHS } from "../lib/paths";
import type { ContractFormInput, ContractFormValues } from "../schemas/contract-schema";
import { invoiceText } from "./contract-parts";

export const BARTER_TEXTS = {
  title: "Troca por insumos",
  intro: "Insumos que o comprador entregou e que este contrato paga em sacas.",
  legend: "Compras de insumos da troca",
  buyerFirst: "Escolha o comprador primeiro.",
  needsFixed: "A troca precisa de preço fixo no contrato.",
  noPermission: "Você não vê as compras de insumos, por isso não pode montar a troca.",
  otherSupplier: "As compras de insumos da troca foram tiradas: elas eram de outro fornecedor.",
  pricingCleared: "A troca precisa de preço fixo no contrato. As compras de insumos foram tiradas da troca.",
  register: "Registrar compra de insumos",
  failed: "Não foi possível carregar as compras de insumos.",
  noPrice: "Informe o preço por saca para ver quantas sacas a troca vale.",
  allInBarter: "Nenhuma: todas as sacas pagam a troca.",
  over: "A troca passa da quantidade do contrato.",
  locked: "Já há entregas neste contrato: a troca não muda mais.",
  buyersBlock: "A troca ainda não aceita mais de um comprador. Tire os outros compradores para montar a troca.",
};

export const BARTER_PAGE_SIZE = 100;

type ContractForm = UseFormReturn<ContractFormInput, unknown, ContractFormValues>;

type Option = {
  id: string;
  purchased_on: string;
  invoice_number: string | null;
  total: number;
  products: string[];
};

export type BarterChoice = ReturnType<typeof useBarterChoice>;

export function useBarterChoice(form: ContractForm, current: Contract | null, locked: boolean) {
  const canRead = useCan("input_purchase:read");
  const partner = useWatch({ control: form.control, name: "partner" });
  const pricing = useWatch({ control: form.control, name: "pricing" });
  const price = useWatch({ control: form.control, name: "price" });
  const quantity = useWatch({ control: form.control, name: "quantity" });
  const chosen = useWatch({ control: form.control, name: "barter" });
  const query = useQuery({
    ...inputPurchaseListQueryOptions({
      supplier_id: partner ?? "",
      in_barter: false,
      status: "registered",
      per_page: BARTER_PAGE_SIZE,
    }),
    enabled: canRead && partner !== null && pricing === "fixed" && !locked,
  });
  const own: Option[] = (current?.barter?.input_purchases ?? []).map((purchase) => ({ ...purchase, products: [] }));
  const free: Option[] = (query.data?.data ?? [])
    .filter((purchase) => !own.some((each) => each.id === purchase.id))
    .map((purchase) => ({
      id: purchase.id,
      purchased_on: purchase.purchased_on,
      invoice_number: purchase.invoice_number,
      total: purchase.total,
      products: purchase.items.map((item) => item.product_name ?? ""),
    }));
  const options = [...own, ...free];
  const checked = options.filter((option) => chosen.includes(option.id));
  const value = checked.reduce((sum, option) => sum + option.total, 0);
  const pricePerSack = typeof price === "number" && price > 0 ? price : null;
  const sacks = pricePerSack !== null && checked.length > 0 ? barterQuantity(value, pricePerSack) : null;
  const cash = sacks !== null && typeof quantity === "number" ? quantity - sacks : null;
  return { canRead, partner, pricing, query, options, chosen, checked, value, pricePerSack, sacks, cash };
}

function productsText(products: string[]): string {
  const [first, ...rest] = products;
  if (first === undefined) return "";
  return rest.length > 0 ? `${first} +${rest.length}` : first;
}

function checkboxName(option: Option): string {
  const invoice = option.invoice_number ? `nota ${option.invoice_number}` : "sem nota";
  return `Usar na troca a compra de ${formatCalendarDate(option.purchased_on)}, ${invoice}, ${formatMoney(option.total)}`;
}

function Figures({ choice, over }: { choice: BarterChoice; over: boolean }) {
  const { sacks, cash, value, pricePerSack, checked } = choice;
  let content: ReactNode = null;
  if (checked.length > 0 && pricePerSack === null) {
    content = <p className="text-muted-foreground">{BARTER_TEXTS.noPrice}</p>;
  } else if (sacks !== null) {
    content = (
      <dl className="grid grid-cols-[auto_1fr] gap-x-4 gap-y-1 tabular-nums">
        <dt className="text-muted-foreground">Troca</dt>
        <dd>
          <Quantity value={sacks} unit="sc" layout="inline" /> (<Money value={value} />)
        </dd>
        <dt className="text-muted-foreground">Em dinheiro</dt>
        <dd>
          {cash === null ? null : cash > 0 ? (
            <Quantity value={cash} unit="sc" layout="inline" />
          ) : over ? (
            "—"
          ) : (
            BARTER_TEXTS.allInBarter
          )}
        </dd>
      </dl>
    );
  }
  return (
    <div role="status" className="text-sm">
      {content}
    </div>
  );
}

function Choices({
  options,
  chosen,
  invalid,
  onToggle,
  firstRef,
}: {
  options: Option[];
  chosen: string[];
  invalid: boolean;
  onToggle: (id: string, checked: boolean) => void;
  firstRef: (element: HTMLButtonElement | null) => void;
}) {
  const isWide = useMediaQuery("(min-width: 640px)", true);
  const box = (option: Option, index: number) => (
    <Checkbox
      ref={index === 0 ? firstRef : undefined}
      checked={chosen.includes(option.id)}
      onCheckedChange={(checked) => onToggle(option.id, checked === true)}
      aria-label={checkboxName(option)}
      aria-invalid={invalid || undefined}
    />
  );
  if (!isWide) {
    return (
      <ul className="flex flex-col gap-2">
        {options.map((option, index) => (
          <li key={option.id}>
            <label className="flex min-h-11 cursor-pointer items-start gap-3 rounded-lg border p-3 text-sm">
              <span className="flex size-6 items-center justify-center">{box(option, index)}</span>
              <span className="flex min-w-0 flex-col tabular-nums">
                <span>
                  {formatCalendarDate(option.purchased_on)} · {invoiceText(option.invoice_number)}
                </span>
                <span className="truncate" title={option.products.join(", ")}>
                  {[productsText(option.products), formatMoney(option.total)].filter(Boolean).join(" · ")}
                </span>
              </span>
            </label>
          </li>
        ))}
      </ul>
    );
  }
  return (
    <div className="rounded-lg border">
      <Table>
        <TableHeader>
          <TableRow className="hover:bg-transparent">
            <TableHead scope="col" className="w-10 rounded-tl-lg bg-muted px-3">
              <span className="sr-only">Escolher</span>
            </TableHead>
            <TableHead scope="col" className="bg-muted px-3 text-right">
              Data
            </TableHead>
            <TableHead scope="col" className="bg-muted px-3">
              Nota
            </TableHead>
            <TableHead scope="col" className="bg-muted px-3">
              Itens
            </TableHead>
            <TableHead scope="col" className="rounded-tr-lg bg-muted px-3 text-right">
              Valor
            </TableHead>
          </TableRow>
        </TableHeader>
        <TableBody>
          {options.map((option, index) => (
            <TableRow key={option.id} className="h-10 hover:bg-transparent">
              <TableCell className="px-3">{box(option, index)}</TableCell>
              <TableCell className="px-3 text-right tabular-nums">{formatCalendarDate(option.purchased_on)}</TableCell>
              <TableCell className="px-3">{invoiceText(option.invoice_number)}</TableCell>
              <TableCell className="max-w-48 truncate px-3" title={option.products.join(", ")}>
                {productsText(option.products)}
              </TableCell>
              <TableCell className="px-3 text-right">
                <Money value={option.total} />
              </TableCell>
            </TableRow>
          ))}
        </TableBody>
      </Table>
    </div>
  );
}

function LockedList({ current }: { current: Contract | null }) {
  const purchases = current?.barter?.input_purchases ?? [];
  return (
    <div className="flex flex-col gap-2">
      {purchases.length > 0 ? (
        <ul aria-label={BARTER_TEXTS.legend} className="flex flex-col gap-1 text-sm tabular-nums">
          {purchases.map((purchase) => (
            <li key={purchase.id}>
              {formatCalendarDate(purchase.purchased_on)} · {invoiceText(purchase.invoice_number)} ·{" "}
              <Money value={purchase.total} />
            </li>
          ))}
        </ul>
      ) : null}
      <p className="text-sm text-muted-foreground">{BARTER_TEXTS.locked}</p>
    </div>
  );
}

export function ContractBarterFields({
  form,
  current,
  locked,
  choice,
}: {
  form: ContractForm;
  current: Contract | null;
  locked: boolean;
  choice: BarterChoice;
}) {
  const id = useId();
  const errorId = `${id}-error`;
  const canCreatePurchases = useCan("input_purchase:create");
  const canReadPartners = useCan("partner:read");
  const { field, fieldState } = useController({ control: form.control, name: "barter" });
  const { canRead, partner, pricing, query, options, chosen } = choice;
  const buyers = useWatch({ control: form.control, name: "buyers" });
  const partnerQuery = useQuery({
    ...partnerQueryOptions(partner ?? ""),
    enabled: current === null && partner !== null && canReadPartners,
  });
  const buyer = current ? current.partner_name : (partnerQuery.data?.name ?? null);
  const over = choice.cash !== null && choice.cash < 0;
  const apiError = fieldState.error?.message;
  const errorMessage = apiError ?? (over ? BARTER_TEXTS.over : null);

  const toggle = (option: string, checked: boolean) => {
    const next = checked ? [...field.value, option] : field.value.filter((each) => each !== option);
    field.onChange(next);
    if (apiError) form.clearErrors("barter");
  };

  let body: ReactNode;
  if (buyers.length > 0 && chosen.length === 0) {
    body = (
      <Alert variant="info">
        <Info aria-hidden="true" />
        <AlertDescription>{BARTER_TEXTS.buyersBlock}</AlertDescription>
      </Alert>
    );
  } else if (locked) {
    body = <LockedList current={current} />;
  } else if (!canRead) {
    body = <p className="text-sm text-muted-foreground">{BARTER_TEXTS.noPermission}</p>;
  } else if (partner === null) {
    body = <p className="text-sm text-muted-foreground">{BARTER_TEXTS.buyerFirst}</p>;
  } else if (pricing !== "fixed") {
    body = (
      <Alert variant="info">
        <Info aria-hidden="true" />
        <AlertDescription>{BARTER_TEXTS.needsFixed}</AlertDescription>
      </Alert>
    );
  } else {
    const subtitle = buyer ? `Compras de insumos de ${buyer}` : BARTER_TEXTS.legend;
    let list: ReactNode;
    if (query.isPending && options.length === 0) {
      list = (
        <div role="status" aria-busy="true" className="flex flex-col gap-2">
          <span className="sr-only">Carregando…</span>
          <Skeleton className="h-10" />
          <Skeleton className="h-10" />
          <Skeleton className="h-10" />
        </div>
      );
    } else if (query.isError && options.length === 0) {
      list = <ErrorAlert message={BARTER_TEXTS.failed} onRetry={() => void query.refetch()} />;
    } else if (options.length === 0) {
      list = (
        <p className="text-sm text-muted-foreground">
          {`Nenhuma compra de insumos de ${buyer ?? "comprador"} livre para a troca. Registre a compra de insumos com ele como fornecedor antes.`}
          {canCreatePurchases ? (
            <>
              {" "}
              <TextLink href={OPERATION_PATHS.newInputPurchase} target="_blank" rel="noopener noreferrer">
                {BARTER_TEXTS.register}
                <ExternalLink aria-hidden="true" className="ml-1 inline size-3.5" />
                <span className="sr-only"> (abre em nova aba)</span>
              </TextLink>
            </>
          ) : null}
        </p>
      );
    } else {
      list = (
        <Choices options={options} chosen={chosen} invalid={errorMessage !== null} onToggle={toggle} firstRef={field.ref} />
      );
    }
    body = (
      <fieldset
        className="flex min-w-0 flex-col gap-3"
        aria-invalid={errorMessage !== null || undefined}
        aria-describedby={errorMessage !== null ? errorId : undefined}
      >
        <legend className="sr-only">{BARTER_TEXTS.legend}</legend>
        <p className="text-sm font-medium">{subtitle}</p>
        {list}
        {query.isError && options.length > 0 ? (
          <ErrorAlert message={BARTER_TEXTS.failed} onRetry={() => void query.refetch()} />
        ) : null}
        <Figures choice={choice} over={over} />
        {errorMessage !== null ? <FieldErrorMessage id={errorId} message={errorMessage} /> : null}
      </fieldset>
    );
  }

  return (
    <div className="flex flex-col gap-3">
      <p className="text-sm text-muted-foreground">{BARTER_TEXTS.intro}</p>
      {body}
    </div>
  );
}
