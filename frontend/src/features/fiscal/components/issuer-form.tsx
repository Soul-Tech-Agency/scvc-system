"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { useForm, useFormState } from "react-hook-form";

import { AddressFields } from "@/components/shared/address-fields";
import { Form } from "@/components/shared/form";
import { FieldErrorMessage, FormField } from "@/components/shared/form-field";
import { Document } from "@/components/shared/formatted-values";
import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { SubmitButton } from "@/components/shared/submit-button";
import { FieldLegend, FieldSet } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import { isApiError } from "@/lib/api/api-error";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { addressFormValues } from "@/lib/form-schemas";
import { formatCount } from "@/lib/formatters";
import { onlyDigits } from "@/lib/masks";
import { notify } from "@/lib/notify";
import { fetchFiscalProfile, fiscalProfileKeys, type FiscalProfile } from "@/lib/records/fiscal-profile";
import { invoiceKeys } from "@/lib/records/invoices";

import { useUpdateFiscalProfile, type UpdateFiscalProfileBody } from "../api/fiscal-profile";
import { TAX_REGIMES, TAX_REGIME_LABELS, asTaxRegime } from "../lib/labels";
import {
  ISSUER_NAME_MAX_LENGTH,
  issuerSchema,
  type IssuerDocumentKind,
  type IssuerInput,
  type IssuerValues,
} from "../schemas/fiscal-profile-schema";
import { ErrorNotice, REFRESH_LABEL, AlertButton } from "./page-parts";

export const ISSUER_TEXTS = {
  legalNameCnpj: "Razão social",
  legalNameCpf: "Nome do produtor",
  tradeName: "Nome fantasia",
  stateRegistration: "Inscrição estadual",
  taxRegime: "Regime tributário",
  taxRegimePlaceholder: "Escolha o regime tributário",
  address: "Endereço",
  series: "Série",
  seriesHelp: "Quase sempre é 1.",
  nextNumber: "Próximo número",
  nextNumberHelp: "Se a companhia já emitiu notas em outro sistema, informe o número seguinte ao da última.",
  nextNumberLocked: "Controlado pelo sistema a cada nota emitida.",
  documentHint: "Vem do cadastro da companhia.",
  save: "Salvar",
  saving: "Salvando…",
  saved: "Alterações salvas.",
  created: "Perfil fiscal salvo.",
} as const;

const NEXT_NUMBER_LOCKED = "next_number_locked";

const ADDRESS_FIELDS = ["zip", "street", "number", "complement", "district", "state", "city", "city_code"] as const;

const API_ERRORS: ApiErrorOptions<IssuerInput> = {
  fields: Object.fromEntries(ADDRESS_FIELDS.map((field) => [field, `address.${field}` as const])),
  codes: { [NEXT_NUMBER_LOCKED]: "none", conflict: "none", not_found: "alert" },
};

function inputOf(profile: FiscalProfile | null): IssuerInput {
  return {
    legal_name: profile?.legal_name ?? "",
    trade_name: profile?.trade_name ?? "",
    state_registration: profile?.state_registration ?? "",
    tax_regime: asTaxRegime(profile?.tax_regime) ?? null,
    address: addressFormValues(profile ? { ...profile.address, complement: profile.address.complement ?? null } : null),
    series: String(profile?.series ?? 1),
    next_number: String(profile?.next_number ?? 1),
  };
}

function sameAddress(a: IssuerValues["address"], b: FiscalProfile["address"]): boolean {
  return ADDRESS_FIELDS.every((field) => (a[field] ?? null) === (b[field] ?? null));
}

function changesOf(values: IssuerValues, profile: FiscalProfile | null, locked: boolean): UpdateFiscalProfileBody {
  if (!profile) {
    return {
      legal_name: values.legal_name,
      ...(values.trade_name ? { trade_name: values.trade_name } : {}),
      state_registration: values.state_registration,
      tax_regime: values.tax_regime,
      address: values.address,
      series: values.series,
      last_homologation_number: values.next_number - 1,
    };
  }
  return {
    ...(values.legal_name !== profile.legal_name ? { legal_name: values.legal_name } : {}),
    ...(values.trade_name !== profile.trade_name ? { trade_name: values.trade_name } : {}),
    ...(values.state_registration !== profile.state_registration
      ? { state_registration: values.state_registration }
      : {}),
    ...(values.tax_regime !== profile.tax_regime ? { tax_regime: values.tax_regime } : {}),
    ...(sameAddress(values.address, profile.address) ? {} : { address: values.address }),
    ...(values.series !== profile.series ? { series: values.series } : {}),
    ...(!locked && values.next_number !== profile.next_number
      ? { last_homologation_number: values.next_number - 1 }
      : {}),
  };
}

function SaveButton() {
  const { isDirty } = useFormState();
  return (
    <div className="flex md:justify-end">
      <SubmitButton
        pendingLabel={ISSUER_TEXTS.saving}
        aria-disabled={!isDirty || undefined}
        onClick={(event) => {
          if (!isDirty) event.preventDefault();
        }}
        className="aria-disabled:cursor-not-allowed aria-disabled:opacity-50 max-md:h-11 max-md:w-full"
      >
        {ISSUER_TEXTS.save}
      </SubmitButton>
    </div>
  );
}

export function IssuerForm({
  profile,
  companyDocument,
  documentKind,
  numberLocked,
}: {
  profile: FiscalProfile | null;
  companyDocument: string;
  documentKind: IssuerDocumentKind;
  numberLocked: boolean;
}) {
  const queryClient = useQueryClient();
  const update = useUpdateFiscalProfile();
  const [conflict, setConflict] = useState<string | null>(null);
  const [lockedByApi, setLockedByApi] = useState(false);
  const [lockMessage, setLockMessage] = useState<string | null>(null);
  const locked = numberLocked || lockedByApi;
  const form = useForm<IssuerInput, unknown, IssuerValues>({
    resolver: zodResolver(issuerSchema(documentKind)),
    mode: "onTouched",
    defaultValues: inputOf(profile),
  });

  const refresh = async () => {
    const fresh = await queryClient.fetchQuery({
      queryKey: fiscalProfileKeys.detail(),
      queryFn: ({ signal }) => fetchFiscalProfile({ signal }),
      staleTime: 0,
    });
    form.reset(inputOf(fresh));
    setConflict(null);
  };

  const onSubmit = async (values: IssuerValues) => {
    setConflict(null);
    try {
      const saved = await update.mutateAsync(changesOf(values, profile, locked));
      form.reset(inputOf(saved));
    } catch (error) {
      if (isApiError(error) && error.code === "conflict") setConflict(error.message);
      if (isApiError(error) && error.code === NEXT_NUMBER_LOCKED) {
        setLockedByApi(true);
        setLockMessage(error.message);
        void queryClient.invalidateQueries({ queryKey: fiscalProfileKeys.all });
        void queryClient.invalidateQueries({ queryKey: invoiceKeys.lists() });
      }
      throw error;
    }
    notify.success(profile ? ISSUER_TEXTS.saved : ISSUER_TEXTS.created);
  };

  const legalNameLabel = documentKind === "cpf" ? ISSUER_TEXTS.legalNameCpf : ISSUER_TEXTS.legalNameCnpj;
  const documentLabel = `${documentKind === "cpf" ? "CPF" : "CNPJ"} do emitente`;

  return (
    <Form form={form} onSubmit={onSubmit} apiErrors={API_ERRORS} className="gap-4">
      {conflict ? (
        <ErrorNotice message={conflict}>
          <AlertButton onClick={() => void refresh()}>{REFRESH_LABEL}</AlertButton>
        </ErrorNotice>
      ) : null}
      <LabeledValueList>
        <LabeledValue
          label={documentLabel}
          value={
            <span className="flex flex-col gap-0.5">
              <Document value={companyDocument} />
              <span className="text-sm text-muted-foreground">{ISSUER_TEXTS.documentHint}</span>
            </span>
          }
        />
      </LabeledValueList>
      <FormField
        control={form.control}
        name="legal_name"
        label={legalNameLabel}
        render={({ field, controlProps }) => (
          <Input {...controlProps} {...field} autoComplete="organization" maxLength={ISSUER_NAME_MAX_LENGTH} />
        )}
      />
      <FormField
        control={form.control}
        name="trade_name"
        label={ISSUER_TEXTS.tradeName}
        optional
        render={({ field, controlProps }) => (
          <Input {...controlProps} {...field} autoComplete="off" maxLength={ISSUER_NAME_MAX_LENGTH} />
        )}
      />
      <div className="grid gap-4 md:grid-cols-2">
        <FormField
          control={form.control}
          name="state_registration"
          label={ISSUER_TEXTS.stateRegistration}
          render={({ field, controlProps }) => (
            <Input
              {...controlProps}
              {...field}
              onChange={(event) => field.onChange(onlyDigits(event.target.value))}
              inputMode="numeric"
              autoComplete="off"
              className="tabular-nums"
            />
          )}
        />
        <FormField
          control={form.control}
          name="tax_regime"
          label={ISSUER_TEXTS.taxRegime}
          render={({ field, controlProps }) => {
            const regime = asTaxRegime(field.value);
            return (
              <Select
                value={regime ?? ""}
                onValueChange={(value) => field.onChange(value)}
                onOpenChange={(open) => {
                  if (!open) field.onBlur();
                }}
              >
                <SelectTrigger {...controlProps} ref={field.ref} className="w-full max-md:h-11">
                  <SelectValue placeholder={ISSUER_TEXTS.taxRegimePlaceholder}>
                    {regime ? TAX_REGIME_LABELS[regime] : null}
                  </SelectValue>
                </SelectTrigger>
                <SelectContent position="popper" align="start">
                  {TAX_REGIMES.map((value) => (
                    <SelectItem key={value} value={value}>
                      {TAX_REGIME_LABELS[value]}
                    </SelectItem>
                  ))}
                </SelectContent>
              </Select>
            );
          }}
        />
      </div>
      <FieldSet className="gap-3">
        <FieldLegend variant="label">{ISSUER_TEXTS.address}</FieldLegend>
        <AddressFields control={form.control} name="address" />
      </FieldSet>
      <div className="grid gap-4 md:grid-cols-2">
        <FormField
          control={form.control}
          name="series"
          label={ISSUER_TEXTS.series}
          description={ISSUER_TEXTS.seriesHelp}
          render={({ field, controlProps }) => (
            <Input
              {...controlProps}
              {...field}
              onChange={(event) => field.onChange(onlyDigits(event.target.value))}
              inputMode="numeric"
              autoComplete="off"
              className="max-w-32 tabular-nums max-md:max-w-none"
            />
          )}
        />
        {locked ? (
          <div className="flex flex-col gap-1">
            <LabeledValueList>
              <LabeledValue
                label={ISSUER_TEXTS.nextNumber}
                className="sm:grid-cols-1 sm:gap-1"
                value={
                  <span className="flex flex-col gap-0.5">
                    <span className="tabular-nums">{formatCount(profile?.next_number ?? 1)}</span>
                    <span className="text-sm text-muted-foreground">{ISSUER_TEXTS.nextNumberLocked}</span>
                  </span>
                }
              />
            </LabeledValueList>
            {lockMessage ? <FieldErrorMessage id="next-number-locked" message={lockMessage} /> : null}
          </div>
        ) : (
          <FormField
            control={form.control}
            name="next_number"
            label={ISSUER_TEXTS.nextNumber}
            description={ISSUER_TEXTS.nextNumberHelp}
            render={({ field, controlProps }) => (
              <Input
                {...controlProps}
                {...field}
                onChange={(event) => field.onChange(onlyDigits(event.target.value))}
                inputMode="numeric"
                autoComplete="off"
                className="max-w-32 tabular-nums max-md:max-w-none"
              />
            )}
          />
        )}
      </div>
      <SaveButton />
    </Form>
  );
}
