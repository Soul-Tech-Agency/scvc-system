"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { useForm } from "react-hook-form";

import { NcmInput } from "@/components/shared/fiscal-inputs";
import { Form } from "@/components/shared/form";
import { FormField } from "@/components/shared/form-field";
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
import { Input } from "@/components/ui/input";
import { isApiError } from "@/lib/api/api-error";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { notify } from "@/lib/notify";
import { useReturnFocus } from "@/lib/use-return-focus";

import { productTaxKeys, useUpdateProductTax } from "../api/product-taxes";
import {
  DEFAULT_UNIT,
  UNIT_MAX_LENGTH,
  productTaxSchema,
  type ProductTaxInput,
  type ProductTaxValues,
} from "../schemas/product-tax-schema";
import { ErrorNotice } from "./page-parts";

export const PRODUCT_TAX_TEXTS = {
  description: "O que sai na nota quando este produto é vendido.",
  ncm: "NCM",
  ncmHelp: "Os 8 números que o seu contador informa para este produto.",
  unit: "Unidade na nota",
  unitHelp: "A nota leva a quantidade em quilos. Mude só se o seu contador pedir.",
  cancel: "Cancelar",
  save: "Salvar",
  saving: "Salvando…",
  saved: "Alterações salvas.",
} as const;

const API_ERRORS: ApiErrorOptions<ProductTaxInput> = { codes: { not_found: "none" } };

export type ProductTaxTarget = { productId: string; name: string; ncm: string | null; unit: string | null };

export function ProductTaxDialog({
  open,
  onOpenChange,
  target,
}: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  target: ProductTaxTarget | null;
}) {
  const queryClient = useQueryClient();
  const update = useUpdateProductTax();
  const returnFocus = useReturnFocus();
  const [gone, setGone] = useState<string | null>(null);
  const [wasOpen, setWasOpen] = useState(open);
  const form = useForm<ProductTaxInput, unknown, ProductTaxValues>({
    resolver: zodResolver(productTaxSchema),
    mode: "onTouched",
    defaultValues: { ncm: "", unit: DEFAULT_UNIT },
  });

  if (open !== wasOpen) {
    setWasOpen(open);
    if (open) {
      setGone(null);
      form.reset({ ncm: target?.ncm ?? "", unit: target?.unit ?? DEFAULT_UNIT });
    }
  }

  const onSubmit = async (values: ProductTaxValues) => {
    if (!target) return;
    setGone(null);
    try {
      await update.mutateAsync({ productId: target.productId, body: values });
    } catch (error) {
      if (isApiError(error) && error.status === 404) {
        setGone(error.message);
        void queryClient.invalidateQueries({ queryKey: productTaxKeys.all });
      }
      throw error;
    }
    notify.success(PRODUCT_TAX_TEXTS.saved);
    onOpenChange(false);
  };

  const pending = update.isPending;

  return (
    <Dialog
      open={open}
      onOpenChange={(next) => {
        if (!pending) onOpenChange(next);
      }}
    >
      <DialogContent
        className="sm:max-w-md"
        showCloseButton={!pending}
        onOpenAutoFocus={(event) => {
          returnFocus.onOpenAutoFocus();
          event.preventDefault();
          form.setFocus("ncm");
        }}
        onCloseAutoFocus={returnFocus.onCloseAutoFocus}
      >
        <DialogHeader>
          <DialogTitle>{`Dados fiscais de ${target?.name ?? ""}`}</DialogTitle>
          <DialogDescription>{PRODUCT_TAX_TEXTS.description}</DialogDescription>
        </DialogHeader>
        <Form form={form} onSubmit={onSubmit} apiErrors={API_ERRORS} warnOnLeave={false} className="gap-4">
          {gone ? <ErrorNotice message={gone} /> : null}
          <FormField
            control={form.control}
            name="ncm"
            label={PRODUCT_TAX_TEXTS.ncm}
            description={PRODUCT_TAX_TEXTS.ncmHelp}
            render={({ field, controlProps }) => (
              <NcmInput
                {...controlProps}
                ref={field.ref}
                name={field.name}
                value={field.value}
                onChange={field.onChange}
                onBlur={field.onBlur}
                className="max-md:h-11 max-md:max-w-none"
              />
            )}
          />
          <FormField
            control={form.control}
            name="unit"
            label={PRODUCT_TAX_TEXTS.unit}
            description={PRODUCT_TAX_TEXTS.unitHelp}
            render={({ field, controlProps }) => (
              <Input
                {...controlProps}
                {...field}
                onChange={(event) => field.onChange(event.target.value.toUpperCase())}
                maxLength={UNIT_MAX_LENGTH}
                autoComplete="off"
                autoCapitalize="characters"
                className="max-w-32 max-md:h-11 max-md:max-w-none"
              />
            )}
          />
          <DialogFooter>
            <Button
              type="button"
              variant="outline"
              disabled={pending}
              onClick={() => onOpenChange(false)}
              className="max-sm:h-11"
            >
              {PRODUCT_TAX_TEXTS.cancel}
            </Button>
            <SubmitButton pendingLabel={PRODUCT_TAX_TEXTS.saving} className="max-sm:h-11">
              {PRODUCT_TAX_TEXTS.save}
            </SubmitButton>
          </DialogFooter>
        </Form>
      </DialogContent>
    </Dialog>
  );
}
