"use client";

import { useQuery } from "@tanstack/react-query";
import { TriangleAlert } from "lucide-react";
import { useEffect, useState } from "react";
import { useFormContext, useWatch } from "react-hook-form";

import { FormField } from "@/components/shared/form-field";
import { MoneyInput } from "@/components/shared/money-input";
import { Button } from "@/components/ui/button";
import { useCan } from "@/lib/account/active-company-context";
import { todayInBrasilia } from "@/lib/period";
import { formatMoney } from "@/lib/formatters";

import { useBoardPricesOfDay } from "../api/board-prices";
import { contractQueryOptions, type Contract } from "../api/contracts";
import { isPricing, toDeliverOf } from "../lib/contracts";
import { deliveredAgainstText, loadPriceText, loadText, valueProgress } from "../lib/contracts-by-value";
import { sacksText } from "../lib/commercial";
import { productBoardPricesPath } from "../lib/paths";
import type { BoardPriceMoment } from "../lib/purchase-moment";
import {
  aboveContractOf,
  lousaPriceOf,
  needsBoardPrice,
  pricePerSackOf,
  purchaseValueOf,
  type PurchasePriceInput,
  type PurchasePricing,
} from "../schemas/purchase-schema";
import { BoardPriceDialog } from "./board-price-dialog";
import { BOARD_PRICE_SELECT_TEXTS, BoardPriceSelect } from "./board-price-select";
import { ContractSelect } from "./contract-select";
import { RadioField } from "@/components/shared/radio-field";
import { TextLink } from "@/components/shared/text-link";

export const PURCHASE_PRICE_TEXTS = {
  pricing: "Preço",
  spot: "Pela lousa do dia",
  contract: "Por um contrato",
  later: "Definir depois",
  boardPrice: "Lousa usada",
  price: "Preço por saca",
  priceAbove: "Preço das sacas acima do contrato",
  perSack: "por saca",
  contractField: "Contrato",
  oneHarvest: "Contratos são de uma safra. Escolha a safra da compra.",
  oneHarvestDialog: "Contratos são de uma safra, e esta compra não tem safra.",
  otherBoardPrice: "Escolha outra lousa.",
  checkPrice: "Confira o preço e envie de novo.",
  spotShown: "Campos da lousa mostrados",
  contractShown: "Campos do contrato mostrados",
  priceHidden: "Campos do preço ocultos",
};

export function contractPriceLine(contract: Pick<Contract, "pricing" | "price_per_sack" | "premium" | "quantity" | "delivered">): string {
  if (contract.pricing === "fixed") return `Preço do contrato: ${formatMoney(contract.price_per_sack)} / sc.`;
  return `Falta entregar ${sacksText(toDeliverOf(contract))}. Adicional do contrato: ${formatMoney(contract.premium ?? 0)} / sc.`;
}

export function exceedsContractLine(remaining: number): string {
  return `Esta compra passa do que falta no contrato: ${sacksText(remaining)}.`;
}

function ByValueNote({ contract, quantity }: { contract: Contract; quantity: number | null }) {
  const form = useFormContext<PurchasePriceInput>();
  const [boardPricePrice, contractPricing] = useWatch({ control: form.control, name: ["boardPricePrice", "contractPricing"] });
  const progress = valueProgress(contract);
  if (!progress) return null;
  const price = pricePerSackOf({
    pricing: "contract",
    boardPrice: null,
    boardPricePrice,
    boardPriceSince: null,
    premium: null,
    contract: contract.id,
    contractPricing,
    contractPrice: contract.price_per_sack,
    contractPremium: contract.premium,
  });
  const load = purchaseValueOf(quantity, price);
  return (
    <span className="flex flex-col gap-1 tabular-nums">
      <span>{deliveredAgainstText(progress)}</span>
      <span>{`Preço do contrato: ${loadPriceText(contract)}.`}</span>
      {load !== null ? <span>{loadText(progress, load)}</span> : null}
    </span>
  );
}

export function useChosenContract(id: string | null) {
  const canRead = useCan("contract:read");
  return useQuery({ ...contractQueryOptions(id ?? ""), enabled: canRead && id !== null, retry: false });
}

const LOCK_WITHOUT_PERMISSION: boolean = false;

export function differenceLine(price: number, lousa: number): string {
  return `${formatMoney(Math.abs(price - lousa))} por saca ${price > lousa ? "acima" : "abaixo"} da lousa.`;
}

export function announcementFor(pricing: PurchasePricing | null): string {
  if (pricing === "spot") return PURCHASE_PRICE_TEXTS.spotShown;
  if (pricing === "contract") return PURCHASE_PRICE_TEXTS.contractShown;
  return PURCHASE_PRICE_TEXTS.priceHidden;
}

export type PurchasePriceFieldsProps = {
  producerId: string | null;
  productId: string | null;
  productName: string | null;
  harvestId: string | null;
  withoutHarvest: boolean;
  date: string | null;
  at?: BoardPriceMoment;
  quantity: number | null;
  remaining: number | null;
  allowLater: boolean;
  insideDialog: boolean;
  onPricingChange?: (pricing: PurchasePricing) => void;
};

export function PurchasePriceFields({
  producerId,
  productId,
  productName,
  harvestId,
  withoutHarvest,
  date,
  at,
  quantity,
  remaining,
  allowLater,
  insideDialog,
  onPricingChange,
}: PurchasePriceFieldsProps) {
  const form = useFormContext<PurchasePriceInput>();
  const canPost = useCan("board_price:create");
  const canReadBoardPrices = useCan("board_price:read");
  const [posting, setPosting] = useState(false);
  const pricing = useWatch({ control: form.control, name: "pricing" });
  const contractId = useWatch({ control: form.control, name: "contract" });
  const contractPricing = useWatch({ control: form.control, name: "contractPricing" });
  const contract = useChosenContract(pricing === "contract" ? contractId : null);
  const chosen = contract.data ?? null;

  useEffect(() => {
    if (!chosen) return;
    const kind = isPricing(chosen.pricing) ? chosen.pricing : null;
    if (form.getValues("contractPricing") !== kind) form.setValue("contractPricing", kind);
    if (form.getValues("contractPrice") !== chosen.price_per_sack) form.setValue("contractPrice", chosen.price_per_sack);
    if (form.getValues("contractPremium") !== chosen.premium) form.setValue("contractPremium", chosen.premium);
  }, [chosen, form]);

  const exceeds = remaining !== null && quantity !== null && quantity > remaining;
  const above = aboveContractOf({ pricing, contractPricing }, quantity, remaining);
  const boardPriceShown = needsBoardPrice({ pricing, contractPricing });
  const mayNegotiate = useCan("price:negotiate");
  const [typed, boardPricePrice, premium, contractPrice, contractPremium] = useWatch({
    control: form.control,
    name: ["price", "boardPricePrice", "premium", "contractPrice", "contractPremium"],
  });
  const suggested = lousaPriceOf({
    pricing,
    contractPricing,
    boardPrice: null,
    boardPricePrice,
    boardPriceSince: null,
    premium,
    contract: contractId,
    contractPrice,
    contractPremium,
  });
  const boardPriceProduct = boardPriceShown && canReadBoardPrices ? productId : null;
  const boardPrices = useBoardPricesOfDay(boardPriceProduct, todayInBrasilia());
  const boardPriceUnread = boardPriceProduct !== null && boardPrices.data === undefined;

  useEffect(() => {
    if ((form.getValues("boardPriceUnread") ?? false) === boardPriceUnread) return;
    form.setValue("boardPriceUnread", boardPriceUnread);
    if (form.getFieldState("boardPrice").error?.type === "custom") void form.trigger("boardPrice");
  }, [boardPriceUnread, form]);

  const postAction = (
    <>
      {insideDialog && productId ? (
        <TextLink href={productBoardPricesPath(productId)}>{BOARD_PRICE_SELECT_TEXTS.post}</TextLink>
      ) : (
        <Button
          type="button"
          variant="outline"
          size="sm"
          onClick={() => setPosting(true)}
          className="max-md:h-11"
        >
          {BOARD_PRICE_SELECT_TEXTS.post}
        </Button>
      )}
    </>
  );

  return (
    <>
      <RadioField
        control={form.control}
        name="pricing"
        legend={PURCHASE_PRICE_TEXTS.pricing}
        options={[
          { value: "spot", label: PURCHASE_PRICE_TEXTS.spot },
          { value: "contract", label: PURCHASE_PRICE_TEXTS.contract, disabled: withoutHarvest },
          ...(allowLater ? [{ value: "later", label: PURCHASE_PRICE_TEXTS.later }] : []),
        ]}
        note={
          withoutHarvest
            ? insideDialog
              ? PURCHASE_PRICE_TEXTS.oneHarvestDialog
              : PURCHASE_PRICE_TEXTS.oneHarvest
            : undefined
        }
        onValueChange={(value) => {
          if (value !== "spot" && value !== "contract" && value !== "later") return;
          form.setValue("price", undefined);
          if (value !== "contract") {
            form.setValue("contract", null);
            form.setValue("contractPricing", null);
            form.setValue("contractPrice", null);
            form.setValue("contractPremium", null);
          }
          onPricingChange?.(value);
        }}
        className={allowLater ? "md:grid-cols-3" : "sm:grid-cols-2"}
      />
      {pricing === "contract" ? (
        <FormField
          control={form.control}
          name="contract"
          label={PURCHASE_PRICE_TEXTS.contractField}
          note={
            chosen && chosen.agreed_value != null ? (
              <ByValueNote contract={chosen} quantity={quantity} />
            ) : chosen ? (
              <span className="flex flex-col gap-1">
                <span className="tabular-nums">{contractPriceLine(chosen)}</span>
                <span aria-live="polite" className="tabular-nums empty:hidden">
                  {exceeds && remaining !== null ? exceedsContractLine(remaining) : null}
                </span>
              </span>
            ) : undefined
          }
          render={({ field, controlProps }) => (
            <ContractSelect
              {...controlProps}
              ref={field.ref}
              kind="purchase"
              preselectOnly
              partnerId={producerId}
              productId={productId}
              harvestId={harvestId}
              value={field.value}
              onChange={(next, picked) => {
                field.onChange(next);
                const kind = picked && isPricing(picked.pricing) ? picked.pricing : null;
                if (kind === "fixed" || form.getValues("contractPricing") === "fixed") form.setValue("price", undefined);
                form.setValue("contractPricing", kind);
                form.setValue("contractPrice", picked?.price_per_sack ?? null);
                form.setValue("contractPremium", picked?.premium ?? null);
              }}
              onBlur={field.onBlur}
            />
          )}
        />
      ) : null}
      {boardPriceShown ? (
        <FormField
          control={form.control}
          name="boardPrice"
          label={PURCHASE_PRICE_TEXTS.boardPrice}
          errorHint={(type) => {
            if (type === "board_price_not_in_effect") {
              return at === undefined ? PURCHASE_PRICE_TEXTS.otherBoardPrice : PURCHASE_PRICE_TEXTS.checkPrice;
            }
            if (type === "board_price_missing" && canPost) return postAction;
            return null;
          }}
          render={({ field, controlProps }) => (
            <BoardPriceSelect
              {...controlProps}
              ref={field.ref}
              productId={productId}
              productName={productName}
              date={date}
              latest
              value={field.value}
              postHref={insideDialog && productId ? productBoardPricesPath(productId) : undefined}
              onChange={(next, entry) => {
                if (at === undefined) field.onChange(next);
                else {
                  form.setValue("boardPrice", next);
                  if (next && form.getFieldState("boardPrice").error?.type !== "board_price_not_in_effect") {
                    form.clearErrors("boardPrice");
                  }
                }
                form.setValue("boardPricePrice", entry?.price_per_sack ?? null);
                form.setValue("boardPriceSince", entry?.effective_at ?? null);
              }}
              onBlur={field.onBlur}
            />
          )}
        />
      ) : null}
      {boardPriceShown || above > 0 ? (
        <FormField
          control={form.control}
          name="price"
          label={above > 0 ? PURCHASE_PRICE_TEXTS.priceAbove : PURCHASE_PRICE_TEXTS.price}
          note={
            above > 0 ? (
              <span className="tabular-nums">{`São ${sacksText(above)}.`}</span>
            ) : (
              <span aria-live="polite" className="empty:hidden">
                {typeof typed === "number" && boardPricePrice !== null && typed !== boardPricePrice ? (
                  <span className="flex items-center gap-1.5">
                    <TriangleAlert aria-hidden="true" className="size-4 shrink-0 text-warning" />
                    {differenceLine(typed, boardPricePrice)}
                  </span>
                ) : null}
              </span>
            )
          }
          render={({ field, controlProps }) => (
            <MoneyInput
              {...controlProps}
              ref={field.ref}
              name={field.name}
              value={field.value === undefined ? suggested : field.value}
              onChange={field.onChange}
              onBlur={field.onBlur}
              suffix={PURCHASE_PRICE_TEXTS.perSack}
              readOnly={LOCK_WITHOUT_PERMISSION && !mayNegotiate}
              className="sm:max-w-60"
            />
          )}
        />
      ) : null}
      {insideDialog ? null : (
        <BoardPriceDialog
          open={posting}
          onOpenChange={setPosting}
          productId={productId}
          onPosted={() => form.clearErrors("boardPrice")}
        />
      )}
    </>
  );
}
