"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useQueryClient } from "@tanstack/react-query";
import { useState, type FormEvent } from "react";
import { useForm, useWatch } from "react-hook-form";

import { CANCEL_LABEL } from "@/components/shared/confirm-dialog";
import { Form } from "@/components/shared/form";
import { SubmitButton } from "@/components/shared/submit-button";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { isApiError } from "@/lib/api/api-error";
import { formatMoney } from "@/lib/formatters";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { notify } from "@/lib/notify";
import { useReturnFocus } from "@/lib/use-return-focus";

import { boardPriceKeys, contractKeys, purchaseKeys } from "../api/keys";
import { useUpdatePurchase, type Purchase } from "../api/purchases";
import { contractDueSentence, producerName, purchaseMomentText, sacksText, spotDueSentence } from "../lib/commercial";
import { termsOf } from "../lib/contracts";
import { brasiliaParts } from "../lib/moment";
import { usePoliteText } from "../lib/use-polite-text";
import {
  EMPTY_PRICE,
  pricePerSackOf,
  purchasePriceAtMomentSchema,
  purchasePriceSchema,
  purchaseValueOf,
  type PurchasePriceInput,
  type PurchasePriceValues,
} from "../schemas/purchase-schema";
import { RefreshAlert } from "./detail-parts";
import { isOverContract, useOverContractConfirm } from "./over-contract-confirm";
import { PurchasePriceFields, announcementFor, useChosenContract } from "./purchase-price-fields";

export const PURCHASE_PRICE_DIALOG_TEXTS = {
  submit: "Definir preço",
  pending: "Salvando…",
  done: "Preço definido.",
  splitLater: "Para dividi-la em parcelas, edite a conta depois.",
};

const API_ERRORS: ApiErrorOptions<PurchasePriceInput> = {
  codes: {
    board_price_missing: "boardPrice",
    board_price_not_in_effect: "boardPrice",
    contract_mismatch: "contract",
    contract_harvest_mismatch: "contract",
    contract_closed: "contract",
    purchase_not_pending: "none",
    conflict: "none",
    not_found: "alert",
    forbidden: "alert",
  },
  fields: {
    contract: "contract",
    "contract.contract_id": "contract",
    "contract.board_price_id": "boardPrice",
    spot_price: "boardPrice",
    "spot_price.board_price_id": "boardPrice",
    "spot_price.premium": "premium",
  },
};

export function purchasePriceTitle(purchase: Pick<Purchase, "product_name">): string {
  return purchase.product_name
    ? `Definir o preço da compra de ${purchase.product_name}`
    : "Definir o preço da compra";
}

export function purchasePriceDescription(
  purchase: Pick<Purchase, "producer_name" | "quantity" | "purchased_on" | "purchased_at">,
): string {
  return `${producerName(purchase)} · ${sacksText(purchase.quantity)} · ${purchaseMomentText(purchase)}`;
}

function stopOuterSubmit(event: FormEvent) {
  event.stopPropagation();
}

type Blocking = { message: string; closes: boolean };

function PriceForm({
  purchase,
  update,
  onDone,
  onCancel,
}: {
  purchase: Purchase;
  update: ReturnType<typeof useUpdatePurchase>;
  onDone: () => void;
  onCancel: () => void;
}) {
  const queryClient = useQueryClient();
  const form = useForm<PurchasePriceInput, unknown, PurchasePriceValues>({
    resolver: zodResolver(purchase.purchased_at ? purchasePriceAtMomentSchema : purchasePriceSchema),
    mode: "onTouched",
    defaultValues: { ...EMPTY_PRICE, pricing: "spot" },
  });
  const [pricing, boardPrice, boardPricePrice, premium, contract, contractPricing, contractPrice, contractPremium] =
    useWatch({
      control: form.control,
      name: [
        "pricing",
        "boardPrice",
        "boardPricePrice",
        "premium",
        "contract",
        "contractPricing",
        "contractPrice",
        "contractPremium",
      ],
    });
  const [blocking, setBlocking] = useState<Blocking | null>(null);
  const overContract = useOverContractConfirm();
  const [announcement, setAnnouncement] = useState("");
  const chosen = useChosenContract(pricing === "contract" ? contract : null).data ?? null;
  const input: PurchasePriceInput = {
    pricing,
    boardPrice,
    boardPricePrice,
    boardPriceSince: null,
    premium,
    contract,
    contractPricing,
    contractPrice,
    contractPremium,
  };
  const price = pricePerSackOf(input);
  const value = purchaseValueOf(purchase.quantity, price);
  const terms = pricing === "contract" && chosen ? termsOf(chosen) : null;
  const due =
    pricing === "spot"
      ? spotDueSentence(purchase.purchased_on, "pagar")
      : terms
        ? contractDueSentence(terms, purchase.purchased_on, "pagar")
        : null;
  const summary =
    price !== null && value !== null
      ? `Preço: ${formatMoney(price)} / sc · Valor: ${formatMoney(value)}`
      : null;
  const polite = usePoliteText([summary, due].filter(Boolean).join(" "));

  const refresh = () => {
    const closes = blocking?.closes ?? false;
    setBlocking(null);
    void queryClient.invalidateQueries({ queryKey: purchaseKeys.all });
    void queryClient.invalidateQueries({ queryKey: contractKeys.all });
    if (closes) onCancel();
  };

  const onSubmit = async (body: PurchasePriceValues) => {
    setBlocking(null);
    try {
      await update.mutateAsync(body).catch(async (refusal: unknown) => {
        if (!isOverContract(refusal) || !(await overContract.ask(refusal.message))) throw refusal;
        await update.mutateAsync({ ...body, confirm_over_contract: true });
      });
    } catch (error) {
      if (isApiError(error)) {
        if (error.code === "purchase_not_pending") setBlocking({ message: error.message, closes: true });
        else if (error.code === "conflict") setBlocking({ message: error.message, closes: false });
        if (error.code === "board_price_not_in_effect" || error.code === "board_price_missing") {
          void queryClient.invalidateQueries({ queryKey: boardPriceKeys.all });
        }
        if (error.code.startsWith("contract_") || error.status === 404) {
          void queryClient.invalidateQueries({ queryKey: contractKeys.all });
        }
      }
      throw error;
    }
    notify.success(PURCHASE_PRICE_DIALOG_TEXTS.done);
    onDone();
  };

  return (
    <>
      <Form form={form} onSubmit={onSubmit} apiErrors={API_ERRORS} warnOnLeave={false} className="gap-4">
        {blocking ? <RefreshAlert message={blocking.message} onRefresh={refresh} /> : null}
        <PurchasePriceFields
          producerId={purchase.producer_id}
          productId={purchase.product_id}
          productName={purchase.product_name}
          harvestId={purchase.harvest_id}
          withoutHarvest={purchase.harvest_id === null}
          date={purchase.purchased_on}
          at={purchase.purchased_at ? Date.parse(purchase.purchased_at) : undefined}
          time={purchase.purchased_at ? brasiliaParts(purchase.purchased_at).time : undefined}
          quantity={purchase.quantity}
          allowLater={false}
          insideDialog
          onPricingChange={(next) => setAnnouncement(announcementFor(next))}
        />
        <div className="flex flex-col gap-1 text-sm">
          {summary ? <p className="font-medium tabular-nums">{summary}</p> : null}
          {due ? <p>{`${due} ${PURCHASE_PRICE_DIALOG_TEXTS.splitLater}`}</p> : null}
        </div>
        <p role="status" className="sr-only">
          {announcement}
        </p>
        <p role="status" className="sr-only">
          {polite}
        </p>
        <DialogFooter>
          <Button type="button" variant="outline" onClick={onCancel}>
            {CANCEL_LABEL}
          </Button>
          <SubmitButton pendingLabel={PURCHASE_PRICE_DIALOG_TEXTS.pending} disabled={blocking?.closes === true}>
            {PURCHASE_PRICE_DIALOG_TEXTS.submit}
          </SubmitButton>
        </DialogFooter>
      </Form>
      {overContract.dialog}
    </>
  );
}

export function PurchasePriceDialog({
  open,
  onOpenChange,
  purchase,
  onPriced,
  onCloseAutoFocus,
}: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  purchase: Purchase | null;
  onPriced?: () => void;
  onCloseAutoFocus?: (event: Event) => void;
}) {
  const returnFocus = useReturnFocus(onCloseAutoFocus);
  const update = useUpdatePurchase(purchase?.id ?? "");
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
    <Dialog open={open && purchase !== null} onOpenChange={changeOpen}>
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
        {purchase ? (
          <>
            <DialogHeader>
              <DialogTitle className="wrap-anywhere">{purchasePriceTitle(purchase)}</DialogTitle>
              <DialogDescription className="wrap-anywhere">{purchasePriceDescription(purchase)}</DialogDescription>
            </DialogHeader>
            <PriceForm
              key={`${purchase.id}-${opening}`}
              purchase={purchase}
              update={update}
              onDone={() => {
                onOpenChange(false);
                onPriced?.();
              }}
              onCancel={() => onOpenChange(false)}
            />
          </>
        ) : null}
      </DialogContent>
    </Dialog>
  );
}
