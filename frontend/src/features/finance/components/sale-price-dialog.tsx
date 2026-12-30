"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useQueryClient } from "@tanstack/react-query";
import { CircleAlert } from "lucide-react";
import { useCallback, useEffect, useRef, useState, type FormEvent } from "react";
import { useForm, useWatch } from "react-hook-form";

import { CANCEL_LABEL } from "@/components/shared/confirm-dialog";
import { DateInput } from "@/components/shared/date-input";
import { Form } from "@/components/shared/form";
import { FormField } from "@/components/shared/form-field";
import { MoneyInput } from "@/components/shared/money-input";
import { PartnerCombobox } from "@/components/shared/partner-combobox";
import { SubmitButton } from "@/components/shared/submit-button";
import { WarningNote } from "@/components/shared/warning-note";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { useCan } from "@/lib/account/active-company-context";
import { ApiError, isApiError } from "@/lib/api/api-error";
import { formatCalendarDate, formatDate, formatMoney } from "@/lib/formatters";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { notify } from "@/lib/notify";
import { partnerKeys } from "@/lib/records/partners";
import { useReturnFocus } from "@/lib/use-return-focus";
import { isCalendarDate } from "@/lib/validators";

import { useBoardPrices, type BoardPrice } from "../api/board-prices";
import { useContractCandidates, type Contract } from "../api/contracts";
import { contractKeys, saleKeys } from "../api/keys";
import { saleQueryOptions, useUpdateSale, type Sale, type UpdateSaleBody } from "../api/sales";
import { useFinanceSettings } from "../api/settings";
import { contractDueSentence, productAndHarvest, sacksText, spotDueSentence } from "../lib/commercial";
import { termsOf } from "../lib/contracts";
import { loadPriceText } from "../lib/contracts-by-value";
import { REMOVED_PARTNER_LABEL } from "../lib/labels";
import { saleSplitPath, titleHref } from "../lib/paths";
import { canSplitSale, errorTitleId, isSplitSale, splitEndingQuestion } from "../lib/sale-split";
import { usePoliteText } from "../lib/use-polite-text";
import {
  changedSaleBody,
  rereadSaleValues,
  salePriceDefaults,
  salePriceSchema,
  type SalePriceInput,
  type SalePriceValues,
} from "../schemas/sale-price-schema";
import { UNCONFIRMED_CODE, useConfirmInForm, type FormQuestion } from "./confirm-in-form";
import { selectableContracts, ContractSelect } from "./contract-select";
import { RefreshAlert } from "./detail-parts";
import { useChosenContract } from "./purchase-price-fields";
import { RadioField } from "@/components/shared/radio-field";
import { TextLink } from "@/components/shared/text-link";
import { valueOf } from "@/lib/grain-value";

export const SALE_PRICE_TEXTS = {
  title: "Definir o comprador e o preço",
  buyer: "Comprador",
  mode: "Como cobrar",
  typed: "Preço digitado",
  contract: "Contrato de venda",
  price: "Preço por saca",
  perSack: "por saca",
  due: "Vencimento",
  contractField: "Contrato",
  toBeFixed: "O preço virá das fixações do contrato. A parte sem fixação continua pendente.",
  noHarvest: "Esta venda saiu sem safra, e contratos são de uma safra.",
  fixHarvest:
    "Se a venda saiu de outra safra, corrija a safra no estoque: no ticket, desfaça o lançamento e relance com a safra do contrato.",
  submit: "Definir comprador e preço",
  pending: "Salvando…",
  priced: "Venda precificada.",
  saved: "Alterações salvas.",
  typedShown: "Campos do preço digitado mostrados",
  contractShown: "Campos do contrato mostrados",
  confirmFar: "Salvar mesmo assim",
  keep: "Manter a divisão entre contratos",
  keepShown: "Divisão entre contratos mantida",
  split: "Esta venda está dividida entre contratos. Mude a divisão em",
  whole: "Para dividir o ticket entre contratos, use",
  divide: "Dividir entre contratos",
  seeTitle: "Ver a conta",
  overTitle: "Lançar acima do contrato?",
  overConfirm: "Lançar assim mesmo",
};

const FAR_FROM_BOARD_PERCENT = 10;

export function farFromBoardText(price: number, board: number, markup: number): string | null {
  const reference = board + markup;
  const percent = (Math.abs(price - reference) * 100) / reference;
  if (percent <= FAR_FROM_BOARD_PERCENT) return null;
  const side = price < reference ? "abaixo" : "acima";
  const name = markup > 0 ? "lousa mais o acréscimo" : "lousa";
  return `Preço ${Math.round(percent)}% ${side} da ${name} (${formatMoney(reference)} por saca). Confira antes de salvar.`;
}

export function boardPriceText(board: Pick<BoardPrice, "price_per_sack" | "effective_at">, markup: number): string {
  const date = formatDate(board.effective_at);
  const price = formatMoney(board.price_per_sack);
  if (markup === 0) return `Lousa de ${date}: ${price} por saca.`;
  return `Lousa de ${date} (${price}) mais o acréscimo da retirada (${formatMoney(markup)}): ${formatMoney(board.price_per_sack + markup)} por saca.`;
}

export function noContractText(buyer: string | null, harvest: string | null): string {
  return `Nenhum contrato aberto de ${buyer ?? REMOVED_PARTNER_LABEL} para a safra ${harvest ?? "Safra removida"}.`;
}

export function pricedForText(buyer: string | null): string {
  return `Venda precificada para ${buyer ?? REMOVED_PARTNER_LABEL}.`;
}

export function saleDialogDescription(sale: Pick<Sale, "quantity" | "product_name" | "harvest_id" | "harvest_name" | "sold_on">): string {
  return `${sacksText(sale.quantity)} de ${productAndHarvest(sale)} · ${formatCalendarDate(sale.sold_on)}`;
}

export function currentBuyerText(sale: Pick<Sale, "buyer_id" | "buyer_name">): string {
  return `Hoje: ${sale.buyer_id === null ? "sem comprador" : (sale.buyer_name ?? REMOVED_PARTNER_LABEL)}`;
}

export function currentPricingText(
  sale: Pick<Sale, "price_per_sack" | "contract_id" | "contract_number"> & { allocations?: readonly unknown[] },
): string | null {
  if (isSplitSale(sale)) return "Hoje: dividida entre contratos";
  if (sale.contract_id !== null) return sale.contract_number ? `Hoje: contrato ${sale.contract_number}` : "Hoje: contrato de venda";
  return sale.price_per_sack === null ? null : `Hoje: ${formatMoney(sale.price_per_sack)} por saca`;
}

function sameSalePricing(sale: Sale, values: Pick<SalePriceInput, "mode" | "price" | "contract">): boolean {
  if (isSplitSale(sale)) return values.mode === "keep";
  if (sale.contract_id !== null) return values.mode === "contract" && values.contract === sale.contract_id;
  return values.mode === "typed" && values.price === sale.price_per_sack;
}

export function overContractText(
  sale: Pick<Sale, "quantity" | "contract_id" | "allocations">,
  contract: Pick<Contract, "id" | "quantity" | "delivered"> | null,
): string | null {
  if (!contract || contract.quantity === null || sale.contract_id === contract.id) return null;
  const counted = sale.allocations
    .filter((allocation) => allocation.contract_id === contract.id)
    .reduce((sum, allocation) => sum + allocation.quantity, 0);
  const over = contract.delivered - counted + sale.quantity - contract.quantity;
  return over > 0 ? `Passa ${sacksText(over)} do contrato. Confira o preço das sacas a mais.` : null;
}

function apiErrorsFor(shown: "price" | "contract" | null): ApiErrorOptions<SalePriceInput> {
  const contract = shown === "contract" ? "contract" : "alert";
  return {
    codes: {
      contract_harvest_mismatch: contract,
      contract_mismatch: contract,
      contract_closed: contract,
      sale_not_pending: "none",
      title_has_settlements: "none",
      sale_split_locked: "none",
      allocation_over_contract: "alert",
      sale_split_confirmation_required: "alert",
      [UNCONFIRMED_CODE]: "none",
      conflict: "none",
      not_found: "alert",
      forbidden: "alert",
    },
    fields:
      shown === "contract"
        ? { buyer_id: "buyer", contract_id: "contract" }
        : shown === "price"
          ? { buyer_id: "buyer", price_per_sack: "price", due_on: "due" }
          : { buyer_id: "buyer" },
  };
}

function stopOuterSubmit(event: FormEvent) {
  event.stopPropagation();
}

type Blocking = { message: string; refresh: "close" | "stay" | null; titleId?: string | null };

const SETTLED_CODES: readonly string[] = ["title_has_settlements", "sale_split_locked"];

function blockingOf(error: ApiError): Blocking | null {
  if (error.code === "sale_not_pending") return { message: error.message, refresh: "close" };
  if (error.code === "conflict") return { message: error.message, refresh: "stay" };
  if (SETTLED_CODES.includes(error.code)) {
    return { message: error.message, refresh: null, titleId: errorTitleId(error) };
  }
  return null;
}

function SalePriceForm({
  sale,
  update,
  onDone,
  onCancel,
}: {
  sale: Sale;
  update: ReturnType<typeof useUpdateSale>;
  onDone: () => void;
  onCancel: () => void;
}) {
  const queryClient = useQueryClient();
  const form = useForm<SalePriceInput, unknown, SalePriceValues>({
    resolver: zodResolver(salePriceSchema),
    mode: "onTouched",
    defaultValues: salePriceDefaults(sale),
  });
  const [buyer, mode, price, contract, due] = useWatch({
    control: form.control,
    name: ["buyer", "mode", "price", "contract", "due"],
  });
  const seen = useRef(sale);
  const [reread, setReread] = useState<Sale | null>(null);
  const [blocking, setBlocking] = useState<Blocking | null>(null);
  const [announcement, setAnnouncement] = useState("");
  const [buyerName, setBuyerName] = useState<string | null>(sale.buyer_name);
  const canReadContracts = useCan("contract:read");
  const canSeeTitles = useCan("title:read");
  const seesCommissions = useCan("commission:read");
  const withoutHarvest = sale.harvest_id === null;
  const candidates = useContractCandidates(
    { kind: "sale", partnerId: buyer, productId: sale.product_id, harvestId: sale.harvest_id },
    { enabled: canReadContracts && mode === "contract" && buyer !== null && !withoutHarvest },
  );
  const noCandidates = candidates.data !== undefined && selectableContracts(candidates.data.data).length === 0;
  const chosen = useChosenContract(mode === "contract" ? contract : null).data ?? null;
  const canReadBoardPrices = useCan("board_price:read");
  const boardPrices = useBoardPrices({ product_id: sale.product_id, per_page: 1 }, { enabled: canReadBoardPrices });
  const board = boardPrices.data?.data.find((each) => each.product_id === sale.product_id) ?? null;
  const toProducer = sale.movement_kind === "transfer";
  const settings = useFinanceSettings({ enabled: toProducer && board !== null });
  const markup = toProducer ? (settings.data?.withdrawal_markup_per_sack ?? null) : 0;
  const reference = board !== null && markup !== null ? board.price_per_sack + markup : null;
  const farText = (typed: unknown) =>
    board !== null && markup !== null && typeof typed === "number" && typed > 0
      ? farFromBoardText(typed, board.price_per_sack, markup)
      : null;
  const farFromBoard = mode === "typed" ? farText(price) : null;
  const [confirmedPrice, setConfirmedPrice] = useState<number | null>(null);
  const holdsSuggestion = useRef(isSplitSale(sale) || sale.price_per_sack === null);
  const terms = chosen ? termsOf(chosen) : null;

  const current = reread ?? sale;
  const split = isSplitSale(current);
  const splitHref = canSplitSale(current) && canReadContracts ? saleSplitPath(sale.id) : null;
  const backTo = useRef<"buyer" | "contract">("buyer");
  const confirmation = useConfirmInForm({
    onBack: () => {
      window.setTimeout(() => form.setFocus(backTo.current), 0);
    },
  });

  useEffect(() => {
    form.setFocus("buyer");
  }, [form]);

  useEffect(() => {
    if (mode !== "typed" || !holdsSuggestion.current || form.getValues("price") === reference) return;
    form.setValue("price", reference);
    form.clearErrors("price");
  }, [mode, reference, form]);

  const takeReread = useCallback(
    (fresh: Sale) => {
      const before = seen.current;
      if (
        before.buyer_id === fresh.buyer_id &&
        before.price_per_sack === fresh.price_per_sack &&
        before.contract_id === fresh.contract_id &&
        isSplitSale(before) === isSplitSale(fresh)
      ) {
        seen.current = fresh;
        return;
      }
      const values = form.getValues();
      const isSuggested = holdsSuggestion.current;
      const next = rereadSaleValues(isSuggested ? { ...values, price: null } : values, before, fresh);
      seen.current = fresh;
      setReread(fresh);
      if (next.buyer !== values.buyer) {
        form.setValue("buyer", next.buyer);
        setBuyerName(fresh.buyer_name);
      }
      if (next.mode !== values.mode) form.setValue("mode", next.mode);
      if (isSuggested ? next.price !== null : next.price !== values.price) {
        holdsSuggestion.current = false;
        form.setValue("price", next.price);
      }
      if (next.contract !== values.contract) form.setValue("contract", next.contract);
    },
    [form],
  );

  useEffect(() => {
    takeReread(sale);
  }, [sale, takeReread]);

  let line: string | null = null;
  if (mode === "typed" && typeof price === "number" && price > 0) {
    line = `Valor: ${formatMoney(valueOf(sale.quantity, price))}. ${spotDueSentence(due && isCalendarDate(due) ? due : sale.sold_on, "receber")}`;
  } else if (mode === "contract" && chosen) {
    const due = terms ? ` ${contractDueSentence(terms, sale.sold_on, "receber")}` : "";
    if (chosen.pricing === "to_be_fixed") line = SALE_PRICE_TEXTS.toBeFixed;
    else if (chosen.pricing === "board_price") line = `Preço do contrato: ${loadPriceText(chosen)}.${due}`;
    else if (chosen.price_per_sack !== null) {
      line = `Preço do contrato: ${formatMoney(chosen.price_per_sack)} / sc. Valor: ${formatMoney(valueOf(sale.quantity, chosen.price_per_sack))}.${due}`;
    }
  }
  const overContract = overContractText(sale, chosen);
  const polite = usePoliteText([line, overContract, farFromBoard].filter(Boolean).join(" "));

  const refresh = async () => {
    const shown = blocking;
    setBlocking(null);
    void queryClient.invalidateQueries({ queryKey: contractKeys.all });
    if (shown?.refresh === "close") {
      void queryClient.invalidateQueries({ queryKey: saleKeys.all });
      onCancel();
      return;
    }
    try {
      takeReread(await queryClient.fetchQuery({ ...saleQueryOptions(sale.id), staleTime: 0 }));
    } catch {
      setBlocking(shown);
    }
    void queryClient.invalidateQueries({ queryKey: saleKeys.all });
  };

  const onSubmit = async (body: SalePriceValues) => {
    setBlocking(null);
    const read = seen.current;
    const changed = changedSaleBody(body, read);
    if (!changed) {
      notify.success(SALE_PRICE_TEXTS.saved);
      onDone();
      return;
    }
    const sent = changed.price_per_sack ?? null;
    if (sent !== null && farText(sent) && sent !== confirmedPrice) {
      setConfirmedPrice(sent);
      throw new ApiError({ status: 0, code: UNCONFIRMED_CODE, message: "" });
    }
    const saved = (updated: Sale) => {
      const priced = updated.buyer_id === body.buyer_id ? SALE_PRICE_TEXTS.priced : pricedForText(updated.buyer_name);
      notify.success(updated.status === "priced" ? priced : SALE_PRICE_TEXTS.saved);
      onDone();
    };
    const confirmed: Pick<UpdateSaleBody, "version" | "confirm_end_allocations" | "confirm_over_contract"> = {};
    const send = async () => saved(await update.mutateAsync({ ...changed, ...confirmed }));
    const endQuestion = (fresh: Sale): FormQuestion => {
      confirmed.version = fresh.version;
      confirmed.confirm_end_allocations = true;
      backTo.current = "buyer";
      return splitEndingQuestion(fresh, {
        buyer: buyerName,
        seesCommissions,
        price: changed.price_per_sack,
        contract: changed.contract_id,
      });
    };
    const questionFor = async (error: unknown): Promise<FormQuestion | null> => {
      if (!isApiError(error)) return null;
      if (error.code === "sale_split_confirmation_required" && !confirmed.confirm_end_allocations) {
        return endQuestion(await queryClient.fetchQuery({ ...saleQueryOptions(sale.id), staleTime: 0 }));
      }
      if (error.code !== "allocation_over_contract" || confirmed.confirm_over_contract) return null;
      confirmed.confirm_over_contract = true;
      backTo.current = "contract";
      return {
        title: SALE_PRICE_TEXTS.overTitle,
        lines: [error.message],
        confirmLabel: SALE_PRICE_TEXTS.overConfirm,
        cancelLabel: CANCEL_LABEL,
      };
    };
    try {
      let question = isSplitSale(read) ? endQuestion(read) : null;
      for (;;) {
        try {
          await (question ? confirmation.ask(question, send) : send());
          return;
        } catch (error) {
          question = await questionFor(error);
          if (!question) throw error;
        }
      }
    } catch (error) {
      if (isApiError(error)) {
        const shown = blockingOf(error);
        if (shown) setBlocking(shown);
        if (error.code.startsWith("contract_")) void queryClient.invalidateQueries({ queryKey: contractKeys.all });
        if (error.status === 404) {
          void queryClient.invalidateQueries({ queryKey: partnerKeys.all });
          void queryClient.invalidateQueries({ queryKey: contractKeys.all });
        }
      }
      throw error;
    }
  };

  const buyerNow = reread && reread.buyer_id !== buyer ? currentBuyerText(reread) : null;
  const pricingNow =
    reread && currentPricingText(reread) !== null && !sameSalePricing(reread, { mode, price, contract })
      ? currentPricingText(reread)
      : null;

  const contractNote =
    withoutHarvest || noCandidates ? (
      <span className="flex flex-col gap-1">
        <span>{withoutHarvest ? SALE_PRICE_TEXTS.noHarvest : noContractText(buyerName, sale.harvest_name)}</span>
        <span>{SALE_PRICE_TEXTS.fixHarvest}</span>
      </span>
    ) : undefined;

  const shownField = mode === "typed" ? "price" : mode === "contract" && !withoutHarvest ? "contract" : null;

  return (
    <Form form={form} onSubmit={onSubmit} apiErrors={apiErrorsFor(shownField)} warnOnLeave={false} className="gap-4">
      {blocking ? (
        blocking.refresh ? (
          <RefreshAlert message={blocking.message} onRefresh={() => void refresh()} />
        ) : (
          <Alert variant="destructive" role="alert">
            <CircleAlert aria-hidden="true" />
            <AlertDescription className="flex flex-col items-start gap-1">
              <p>{blocking.message}</p>
              {blocking.titleId && canSeeTitles ? (
                <TextLink href={titleHref(blocking.titleId, "receivable")} className="text-current">
                  {SALE_PRICE_TEXTS.seeTitle}
                </TextLink>
              ) : null}
            </AlertDescription>
          </Alert>
        )
      ) : null}
      <FormField
        control={form.control}
        name="buyer"
        label={SALE_PRICE_TEXTS.buyer}
        note={buyerNow}
        render={({ field, controlProps }) => (
          <PartnerCombobox
            {...controlProps}
            ref={field.ref}
            value={field.value}
            placeholder="Escolha o comprador"
            onChange={(next, partner) => {
              if (next !== field.value) form.setValue("contract", null);
              setBuyerName(partner?.name ?? null);
              field.onChange(next);
            }}
            onBlur={field.onBlur}
          />
        )}
      />
      <RadioField
        control={form.control}
        name="mode"
        legend={SALE_PRICE_TEXTS.mode}
        options={[
          ...(split ? [{ value: "keep", label: SALE_PRICE_TEXTS.keep }] : []),
          { value: "typed", label: SALE_PRICE_TEXTS.typed },
          { value: "contract", label: SALE_PRICE_TEXTS.contract, disabled: withoutHarvest },
        ]}
        note={withoutHarvest ? contractNote : pricingNow}
        onValueChange={(next) =>
          setAnnouncement(
            next === "contract"
              ? SALE_PRICE_TEXTS.contractShown
              : next === "keep"
                ? SALE_PRICE_TEXTS.keepShown
                : SALE_PRICE_TEXTS.typedShown,
          )
        }
        className="sm:grid-cols-2"
      />
      {split || splitHref ? (
        <p className="text-sm text-muted-foreground">
          {split ? SALE_PRICE_TEXTS.split : SALE_PRICE_TEXTS.whole} «
          {splitHref ? <TextLink href={splitHref}>{SALE_PRICE_TEXTS.divide}</TextLink> : SALE_PRICE_TEXTS.divide}».
        </p>
      ) : null}
      {mode === "typed" ? (
        <FormField
          control={form.control}
          name="price"
          label={SALE_PRICE_TEXTS.price}
          description={board !== null && markup !== null ? boardPriceText(board, markup) : undefined}
          render={({ field, controlProps }) => (
            <MoneyInput
              {...controlProps}
              ref={field.ref}
              name={field.name}
              value={field.value}
              onChange={(next) => {
                if (next !== field.value) holdsSuggestion.current = false;
                field.onChange(next);
              }}
              onBlur={field.onBlur}
              suffix={SALE_PRICE_TEXTS.perSack}
              className="sm:max-w-60"
            />
          )}
        />
      ) : null}
      {mode === "typed" ? (
        <FormField
          control={form.control}
          name="due"
          label={SALE_PRICE_TEXTS.due}
          render={({ field, controlProps }) => (
            <DateInput
              {...controlProps}
              ref={field.ref}
              name={field.name}
              value={field.value ?? ""}
              onChange={field.onChange}
              onBlur={field.onBlur}
              className="sm:max-w-60"
            />
          )}
        />
      ) : null}
      {mode === "contract" && !withoutHarvest ? (
        <FormField
          control={form.control}
          name="contract"
          label={SALE_PRICE_TEXTS.contractField}
          note={contractNote}
          render={({ field, controlProps }) => (
            <ContractSelect
              {...controlProps}
              ref={field.ref}
              kind="sale"
              preselectOnly
              partnerId={buyer}
              productId={sale.product_id}
              harvestId={sale.harvest_id}
              emptyText={noContractText(buyerName, sale.harvest_name)}
              value={field.value}
              onChange={(next) => field.onChange(next)}
              onBlur={field.onBlur}
            />
          )}
        />
      ) : null}
      {line ? <p className="text-sm tabular-nums">{line}</p> : null}
      {overContract ? <WarningNote>{overContract}</WarningNote> : null}
      {farFromBoard ? <WarningNote>{farFromBoard}</WarningNote> : null}
      <p role="status" className="sr-only">
        {polite}
      </p>
      <p role="status" className="sr-only">
        {announcement}
      </p>
      <DialogFooter>
        <Button type="button" variant="outline" onClick={onCancel}>
          {CANCEL_LABEL}
        </Button>
        <SubmitButton
          pendingLabel={SALE_PRICE_TEXTS.pending}
          disabled={blocking?.refresh === "close"}
        >
          {farFromBoard && confirmedPrice === price ? SALE_PRICE_TEXTS.confirmFar : SALE_PRICE_TEXTS.submit}
        </SubmitButton>
      </DialogFooter>
      {confirmation.dialog}
    </Form>
  );
}

export function SalePriceDialog({
  open,
  onOpenChange,
  sale,
  onDone,
  onCloseAutoFocus,
}: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  sale: Sale | null;
  onDone?: () => void;
  onCloseAutoFocus?: (event: Event) => void;
}) {
  const returnFocus = useReturnFocus(onCloseAutoFocus);
  const update = useUpdateSale(sale?.id ?? "");
  const [opening, setOpening] = useState(0);
  const [wasOpen, setWasOpen] = useState(open);

  if (open !== wasOpen) {
    setWasOpen(open);
    if (open) setOpening((count) => count + 1);
  }

  const changeOpen = (next: boolean) => {
    if (update.isPending && !next) return;
    onOpenChange(next);
  };

  return (
    <Dialog open={open && sale !== null} onOpenChange={changeOpen}>
      <DialogContent
        className="sm:max-w-lg"
        onOpenAutoFocus={returnFocus.onOpenAutoFocus}
        onCloseAutoFocus={returnFocus.onCloseAutoFocus}
        onEscapeKeyDown={(event) => {
          if (update.isPending) event.preventDefault();
        }}
        onInteractOutside={(event) => {
          if (update.isPending) event.preventDefault();
        }}
        onSubmit={stopOuterSubmit}
      >
        {sale ? (
          <>
            <DialogHeader>
              <DialogTitle>{SALE_PRICE_TEXTS.title}</DialogTitle>
              <DialogDescription className="wrap-anywhere">{saleDialogDescription(sale)}</DialogDescription>
            </DialogHeader>
            <SalePriceForm
              key={`${sale.id}-${opening}`}
              sale={sale}
              update={update}
              onDone={() => {
                onOpenChange(false);
                onDone?.();
              }}
              onCancel={() => onOpenChange(false)}
            />
          </>
        ) : null}
      </DialogContent>
    </Dialog>
  );
}
