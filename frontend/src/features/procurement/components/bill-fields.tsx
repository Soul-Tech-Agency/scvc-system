"use client";

import { useId, type ReactNode, type Ref } from "react";
import { useFormContext, useWatch } from "react-hook-form";

import { DateInput } from "@/components/shared/date-input";
import { FieldLabelText, FormField } from "@/components/shared/form-field";
import { PARTNER_CREATE_HREF, PartnerCombobox } from "@/components/shared/partner-combobox";
import { QuantityInput } from "@/components/shared/quantity-input";
import { RadioField } from "@/components/shared/radio-field";
import { Button } from "@/components/ui/button";
import { FieldDescription, FieldLegend, FieldSet } from "@/components/ui/field";
import { useActiveCompany } from "@/lib/account/active-company-context";
import type { QuantityUnit } from "@/lib/units";

import { BILL_FIELDS, STOCK_BILL_FIELDS, isBlank, type BillField, type BillValues } from "../schemas/procurement-schemas";

export type RenderCategory = (field: {
  id: string;
  value: string | null;
  onChange: (value: string | null) => void;
  onBlur: () => void;
  ref: Ref<HTMLButtonElement>;
  "aria-invalid": true | undefined;
  "aria-describedby": string | undefined;
}) => ReactNode;

export type StockItem = { unit: QuantityUnit; ordered: string };

const UNIT_WORDS: Record<QuantityUnit, string> = { kg: "quilos", L: "litros", sc: "sacas", un: "unidades" };

const ARRIVAL_OPTIONS = [
  {
    value: "arrived",
    label: "Já chegou",
    description:
      "Tudo o que está na compra entra no estoque agora, com a data da compra. Se chegou em outro dia, em partes ou com diferença, escolha “Ainda não chegou” e use “Receber”.",
  },
  {
    value: "waiting",
    label: "Ainda não chegou",
    description: "A conta a pagar é criada agora. O estoque só aumenta quando a chegada for registrada em “Receber”.",
  },
];

export function BillFields({
  storeName,
  stock,
  renderCategory,
}: {
  storeName: string;
  stock: StockItem | null;
  renderCategory: RenderCategory;
}) {
  const fields: readonly BillField[] = stock ? STOCK_BILL_FIELDS : BILL_FIELDS;
  const form = useFormContext<BillValues>();
  const hintId = useId();
  const isFarm = useActiveCompany()?.company.kind === "farm";
  const isFilled = useWatch({ control: form.control, name: fields }).some((value) => !isBlank(value));

  const recheck = () => {
    if (fields.some((name) => form.getFieldState(name).error)) void form.trigger(fields);
  };
  const clear = () => {
    for (const name of BILL_FIELDS) form.setValue(name, "");
    form.setValue("quantity", null);
    form.setValue("arrival", "");
    form.clearErrors(fields);
    form.setFocus("partner_id");
  };

  return (
    <FieldSet aria-describedby={hintId} className="gap-4">
      <FieldLegend variant="label">
        <FieldLabelText label={stock ? "Compra de insumos" : "Conta a pagar"} optional />
      </FieldLegend>
      {stock ? (
        <FieldDescription id={hintId}>
          Com tudo preenchido, a compra de insumos é registrada junto, com a conta a pagar. Sem nada, o financeiro é avisado para
          lançar. Se o item não vai para o estoque, como um combustível posto direto em um carro, deixe tudo em branco e, depois de
          marcar, use “Lançar despesa”.
        </FieldDescription>
      ) : (
        <FieldDescription id={hintId}>
          Com os três preenchidos, a conta é criada junto. Sem eles, o financeiro é avisado para lançar. Se o item entra no estoque
          {isFarm ? ", ou a despesa é só de um talhão" : ""}, deixe os três em branco e, depois de marcar, use “Lançar despesa”.
        </FieldDescription>
      )}
      <FormField
        control={form.control}
        name="partner_id"
        label="Fornecedor"
        render={({ field, controlProps }) => (
          <PartnerCombobox
            {...controlProps}
            aria-required={undefined}
            ref={field.ref}
            value={field.value || null}
            onChange={(next) => {
              field.onChange(next ?? "");
              recheck();
            }}
            onBlur={field.onBlur}
            typeFirst="supplier"
            initialSearch={storeName}
            createHref={`${PARTNER_CREATE_HREF}?tipo=supplier`}
            createInNewTab
          />
        )}
      />
      <div className="grid gap-4 sm:grid-cols-2">
        <FormField
          control={form.control}
          name="category_id"
          label="Categoria"
          render={({ field, controlProps }) =>
            renderCategory({
              id: controlProps.id,
              value: field.value || null,
              onChange: (next) => {
                field.onChange(next ?? "");
                recheck();
              },
              onBlur: field.onBlur,
              ref: field.ref,
              "aria-invalid": controlProps["aria-invalid"],
              "aria-describedby": controlProps["aria-describedby"],
            })
          }
        />
        <FormField
          control={form.control}
          name="due_on"
          label="Vencimento"
          render={({ field, controlProps }) => (
            <DateInput
              {...controlProps}
              aria-required={undefined}
              name={field.name}
              ref={field.ref}
              value={field.value}
              onChange={(next) => {
                field.onChange(next);
                recheck();
              }}
              onBlur={field.onBlur}
            />
          )}
        />
      </div>
      {stock ? (
        <>
          <FormField
            control={form.control}
            name="quantity"
            label="Quantidade"
            description={`O pedido foi de ${stock.ordered}. Digite a quantidade na unidade do estoque: ${UNIT_WORDS[stock.unit]}.`}
            render={({ field, controlProps }) => (
              <QuantityInput
                {...controlProps}
                aria-required={undefined}
                unit={stock.unit}
                name={field.name}
                ref={field.ref}
                value={field.value}
                onChange={(next) => {
                  field.onChange(next);
                  recheck();
                }}
                onBlur={field.onBlur}
              />
            )}
          />
          <RadioField
            control={form.control}
            name="arrival"
            legend="O insumo já chegou?"
            options={ARRIVAL_OPTIONS}
            onValueChange={recheck}
          />
        </>
      ) : null}
      {isFilled ? (
        <Button type="button" variant="link" className="self-start px-0 max-md:h-11" onClick={clear}>
          {stock ? "Deixar tudo em branco" : "Deixar os três em branco"}
        </Button>
      ) : null}
    </FieldSet>
  );
}
