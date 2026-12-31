"use client";

import { useId, type ReactNode, type Ref } from "react";
import { useFormContext, useWatch } from "react-hook-form";

import { DateInput } from "@/components/shared/date-input";
import { FieldLabelText, FormField } from "@/components/shared/form-field";
import { PARTNER_CREATE_HREF, PartnerCombobox } from "@/components/shared/partner-combobox";
import { Button } from "@/components/ui/button";
import { FieldDescription, FieldLegend, FieldSet } from "@/components/ui/field";
import { useActiveCompany } from "@/lib/account/active-company-context";

import { BILL_FIELDS, type BillValues } from "../schemas/procurement-schemas";

export type RenderCategory = (field: {
  id: string;
  value: string | null;
  onChange: (value: string | null) => void;
  onBlur: () => void;
  ref: Ref<HTMLButtonElement>;
  "aria-invalid": true | undefined;
  "aria-describedby": string | undefined;
}) => ReactNode;

export function BillFields({ storeName, renderCategory }: { storeName: string; renderCategory: RenderCategory }) {
  const form = useFormContext<BillValues>();
  const hintId = useId();
  const isFarm = useActiveCompany()?.company.kind === "farm";
  const isFilled = useWatch({ control: form.control, name: BILL_FIELDS }).some((value) => value !== "");

  const recheck = () => {
    if (BILL_FIELDS.some((name) => form.getFieldState(name).error)) void form.trigger(BILL_FIELDS);
  };
  const clear = () => {
    for (const name of BILL_FIELDS) form.setValue(name, "");
    form.clearErrors(BILL_FIELDS);
    form.setFocus("partner_id");
  };

  return (
    <FieldSet aria-describedby={hintId} className="gap-4">
      <FieldLegend variant="label">
        <FieldLabelText label="Conta a pagar" optional />
      </FieldLegend>
      <FieldDescription id={hintId}>
        Com os três preenchidos, a conta é criada junto. Sem eles, o financeiro é avisado para lançar. Se o item entra no estoque
        {isFarm ? ", ou a despesa é só de um talhão" : ""}, deixe os três em branco e, depois de marcar, use “Lançar despesa”.
      </FieldDescription>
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
      {isFilled ? (
        <Button type="button" variant="link" className="self-start px-0 max-md:h-11" onClick={clear}>
          Deixar os três em branco
        </Button>
      ) : null}
    </FieldSet>
  );
}
