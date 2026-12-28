"use client";

import { useQuery } from "@tanstack/react-query";
import { ChevronRight, CircleAlert, Info } from "lucide-react";
import { useId, useState } from "react";
import { useController, useWatch, type UseFormReturn } from "react-hook-form";

import { FocusedAlertAction } from "@/components/shared/focused-alert";
import { FieldErrorMessage } from "@/components/shared/form-field";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Collapsible, CollapsibleContent, CollapsibleTrigger } from "@/components/ui/collapsible";
import { useCan } from "@/lib/account/active-company-context";
import { partnerQueryOptions } from "@/lib/records/partners";

import type { Contract } from "../api/contracts";
import { pricingOf, type ContractFormInput, type ContractFormValues } from "../schemas/contract-schema";
import { BUYERS_TEXTS, ContractBuyersEditor, type BuyerInfo } from "./contract-buyers-editor";
import { additionalBuyerIdsOf } from "../lib/contracts";

type ContractForm = UseFormReturn<ContractFormInput, unknown, ContractFormValues>;

const IN_USE_CODE = "contract_buyer_in_use";

function InfoNote({ text }: { text: string }) {
  return (
    <Alert variant="info">
      <Info aria-hidden="true" />
      <AlertDescription>{text}</AlertDescription>
    </Alert>
  );
}

export function usePrincipal(partnerId: string | null, current: Contract | null): BuyerInfo | null {
  const canRead = useCan("partner:read");
  const query = useQuery({
    ...partnerQueryOptions(partnerId ?? ""),
    enabled: current === null && partnerId !== null && canRead,
  });
  if (partnerId === null) return null;
  if (current) {
    const principal = current.buyers?.find((buyer) => buyer.principal);
    return { id: partnerId, name: principal?.name ?? current.partner_name, document: principal?.document ?? null };
  }
  return { id: partnerId, name: query.data?.name ?? null, document: query.data?.document ?? null };
}

export function ContractBuyersSection({
  form,
  current,
  onAnnounce,
}: {
  form: ContractForm;
  current: Contract | null;
  onAnnounce: (text: string) => void;
}) {
  const id = useId();
  const errorId = `${id}-error`;
  const kind = useWatch({ control: form.control, name: "kind" });
  const partner = useWatch({ control: form.control, name: "partner" });
  const [chosenPricing, basis, loadPrice] = useWatch({ control: form.control, name: ["pricing", "basis", "loadPrice"] });
  const pricing = pricingOf({ kind, basis, loadPrice, pricing: chosenPricing });
  const barter = useWatch({ control: form.control, name: "barter" });
  const { field, fieldState } = useController({ control: form.control, name: "buyers" });
  const principal = usePrincipal(partner, current);
  const [open, setOpen] = useState(field.value.length > 0);
  const error = fieldState.error;
  const expanded = open || Boolean(error);
  const inUse = error?.type === IN_USE_CODE;

  if (kind !== "sale") return null;

  const reload = () => {
    form.setValue("buyers", current ? additionalBuyerIdsOf(current) : [], { shouldDirty: false });
    form.clearErrors("buyers");
    onAnnounce("Compradores recarregados.");
  };

  const blockedText =
    pricing === "board_price"
      ? BUYERS_TEXTS.needsFixedLoadPrice
      : pricing === "to_be_fixed"
        ? BUYERS_TEXTS.needsFixedPrice
        : barter.length > 0
          ? BUYERS_TEXTS.barterBlocks
          : null;
  const hasBuyers = field.value.length > 0;

  let body;
  if (principal === null) {
    body = <p className="text-sm text-muted-foreground">{BUYERS_TEXTS.buyerFirst}</p>;
  } else {
    body = (
      <>
        {blockedText ? <InfoNote text={blockedText} /> : null}
        {inUse ? (
          <Alert variant="destructive" role="alert">
            <CircleAlert aria-hidden="true" />
            <AlertDescription className="flex flex-col items-start gap-2">
              {error?.message}
              <FocusedAlertAction onClick={reload}>{BUYERS_TEXTS.reload}</FocusedAlertAction>
            </AlertDescription>
          </Alert>
        ) : null}
        {!blockedText || hasBuyers ? (
          <ContractBuyersEditor
            value={field.value}
            principal={principal}
            known={current?.buyers?.map((buyer) => ({ id: buyer.partner_id, name: buyer.name, document: buyer.document }))}
            onChange={(next) => {
              field.onChange(next);
              if (error) form.clearErrors("buyers");
            }}
            invalid={Boolean(error) && !inUse}
            describedBy={error && !inUse ? errorId : undefined}
            pickerRef={field.ref}
            canAdd={!blockedText}
          />
        ) : null}
        {error && !inUse ? <FieldErrorMessage id={errorId} message={error.message} /> : null}
      </>
    );
  }

  const count = field.value.length;
  return (
    <Collapsible open={expanded} onOpenChange={setOpen} className="flex flex-col gap-1">
      <CollapsibleTrigger asChild>
        <Button type="button" variant="ghost" className="group -ml-2.5 self-start">
          <ChevronRight
            aria-hidden="true"
            data-icon="inline-start"
            className="transition-transform group-data-[state=open]:rotate-90 motion-reduce:transition-none"
          />
          {expanded || count === 0 ? `${BUYERS_TEXTS.title} (opcional)` : `${BUYERS_TEXTS.title} (${count})`}
        </Button>
      </CollapsibleTrigger>
      <CollapsibleContent className="flex flex-col gap-3 pt-2">{body}</CollapsibleContent>
    </Collapsible>
  );
}
