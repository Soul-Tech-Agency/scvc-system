"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useQueryClient } from "@tanstack/react-query";
import { TriangleAlert } from "lucide-react";
import { useEffect, useId, useState, type RefObject } from "react";
import { useForm, useFormState, useWatch, type Control } from "react-hook-form";

import { AddressFields } from "@/components/shared/address-fields";
import { Form } from "@/components/shared/form";
import { FieldErrorMessage, FormField } from "@/components/shared/form-field";
import { Document } from "@/components/shared/formatted-values";
import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { SubmitButton } from "@/components/shared/submit-button";
import { Alert, AlertDescription } from "@/components/ui/alert";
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
import { onlyDigits } from "@/lib/masks";
import { notify } from "@/lib/notify";
import { fetchFiscalProfile, fiscalProfileKeys, type FiscalProfile } from "@/lib/records/fiscal-profile";

import { useUpdateFiscalProfile, type UpdateFiscalProfileBody } from "../api/fiscal-profile";
import {
  PAYMENT_MEANS,
  PAYMENT_MEANS_LABELS,
  TAX_REGIMES,
  TAX_REGIME_LABELS,
  asPaymentMeans,
  asTaxRegime,
} from "../lib/labels";
import {
  EXHAUSTED_NEXT_NUMBER,
  LAST_NUMBER_MAX,
  NUMBERING_TEXTS,
  nextNoteText,
  nextNumberText,
  seriesChangeText,
} from "../lib/numbering-texts";
import {
  ISSUER_NAME_MAX_LENGTH,
  issuerSchema,
  parseWholeNumber,
  seriesChanged,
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
  paymentMeans: "Meio de pagamento na nota",
  paymentMeansPlaceholder: "Escolha o meio de pagamento",
  paymentMeansHelp: "Vai nas parcelas da nota. Sem ele, nenhuma nota é emitida.",
  address: "Endereço",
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

type Environment = "homologation" | "production";

const LAST_NUMBER_FIELD = {
  homologation: "last_homologation_number",
  production: "last_production_number",
} as const satisfies Record<Environment, keyof UpdateFiscalProfileBody>;

type Locks = Record<Environment, boolean>;

const ENVIRONMENTS = ["homologation", "production"] as const satisfies readonly Environment[];

function typedSeriesChanged(typed: string, profile: FiscalProfile | null): boolean {
  return profile !== null && seriesChanged(parseWholeNumber(typed, Number.MAX_SAFE_INTEGER), profile.series);
}

function lastNumberOf(next: number | null | undefined): number | null {
  return next == null ? null : next - 1;
}

function inputOf(profile: FiscalProfile | null): IssuerInput {
  const homologation = lastNumberOf(profile?.next_number);
  const production = lastNumberOf(profile?.next_production_number);
  return {
    legal_name: profile?.legal_name ?? "",
    trade_name: profile?.trade_name ?? "",
    state_registration: profile?.state_registration ?? "",
    tax_regime: asTaxRegime(profile?.tax_regime) ?? null,
    payment_means: asPaymentMeans(profile?.payment_means),
    address: addressFormValues(profile ? { ...profile.address, complement: profile.address.complement ?? null } : null),
    series: profile?.series == null ? "" : String(profile.series),
    last_homologation_number: homologation === null ? "" : String(homologation),
    last_production_number: production === null ? "" : String(production),
  };
}

function sameAddress(a: IssuerValues["address"], b: FiscalProfile["address"]): boolean {
  return ADDRESS_FIELDS.every((field) => (a[field] ?? null) === (b[field] ?? null));
}

function numberChange(
  key: "series" | "last_homologation_number" | "last_production_number",
  typed: number | null,
  stored: number | null,
  locked = false,
): Partial<UpdateFiscalProfileBody> {
  return !locked && typed !== null && typed !== stored ? { [key]: typed } : {};
}

function changesOf(values: IssuerValues, profile: FiscalProfile | null, locks: Locks): UpdateFiscalProfileBody {
  if (!profile) {
    return {
      legal_name: values.legal_name,
      ...(values.trade_name ? { trade_name: values.trade_name } : {}),
      state_registration: values.state_registration,
      tax_regime: values.tax_regime,
      ...(values.payment_means ? { payment_means: values.payment_means } : {}),
      address: values.address,
      ...numberChange("series", values.series, null),
      ...numberChange("last_homologation_number", values.last_homologation_number, null),
      ...numberChange("last_production_number", values.last_production_number, null),
    };
  }
  return {
    ...(values.legal_name !== profile.legal_name ? { legal_name: values.legal_name } : {}),
    ...(values.trade_name !== profile.trade_name ? { trade_name: values.trade_name } : {}),
    ...(values.state_registration !== profile.state_registration
      ? { state_registration: values.state_registration }
      : {}),
    ...(values.tax_regime !== profile.tax_regime ? { tax_regime: values.tax_regime } : {}),
    ...(values.payment_means && values.payment_means !== profile.payment_means
      ? { payment_means: values.payment_means }
      : {}),
    ...(sameAddress(values.address, profile.address) ? {} : { address: values.address }),
    ...numberChange("series", values.series, profile.series),
    ...(seriesChanged(values.series, profile.series)
      ? {
          ...numberChange("last_homologation_number", values.last_homologation_number, null),
          ...numberChange("last_production_number", values.last_production_number, null),
        }
      : numbersOf(values, profile, locks)),
  };
}

function numbersOf(values: IssuerValues, profile: FiscalProfile, locks: Locks): UpdateFiscalProfileBody {
  return {
    ...numberChange(
      "last_homologation_number",
      values.last_homologation_number,
      lastNumberOf(profile.next_number),
      locks.homologation,
    ),
    ...numberChange(
      "last_production_number",
      values.last_production_number,
      lastNumberOf(profile.next_production_number),
      locks.production,
    ),
  };
}

function LastNumberField({
  control,
  environment,
  locked,
  next,
  lockMessage,
  inputRef,
}: {
  control: Control<IssuerInput, unknown, IssuerValues>;
  environment: Environment;
  locked: boolean;
  next: number | null;
  lockMessage: string | null;
  inputRef?: RefObject<HTMLInputElement | null>;
}) {
  const name = LAST_NUMBER_FIELD[environment];
  const typed = useWatch({ control, name });
  const last = parseWholeNumber(typed, LAST_NUMBER_MAX);
  const lockId = useId();
  return (
    <FieldSet className="gap-2">
      <FieldLegend variant="label">{NUMBERING_TEXTS[environment]}</FieldLegend>
      {locked && next !== null ? (
        next >= EXHAUSTED_NEXT_NUMBER ? (
          <p className="flex items-start gap-2">
            <TriangleAlert aria-hidden="true" className="mt-0.5 size-4 shrink-0 text-warning" />
            <span>{NUMBERING_TEXTS.seriesExhausted}</span>
          </p>
        ) : (
          <p className="tabular-nums">{nextNumberText(next)}</p>
        )
      ) : (
        <FormField
          control={control}
          name={name}
          label={NUMBERING_TEXTS.lastNumber}
          description={last === null || last === 0 ? NUMBERING_TEXTS.noNoteYet : undefined}
          note={<span aria-live="polite">{last == null ? "" : nextNoteText(last + 1)}</span>}
          render={({ field, controlProps }) => (
            <Input
              {...controlProps}
              aria-required={undefined}
              {...field}
              ref={(element) => {
                field.ref(element);
                if (inputRef) inputRef.current = element;
              }}
              onChange={(event) => field.onChange(onlyDigits(event.target.value))}
              inputMode="numeric"
              autoComplete="off"
              maxLength={9}
              className="max-w-40 tabular-nums max-md:max-w-none"
            />
          )}
        />
      )}
      {lockMessage ? <FieldErrorMessage id={lockId} message={lockMessage} /> : null}
    </FieldSet>
  );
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
        className="aria-disabled:cursor-not-allowed aria-disabled:opacity-50 max-md:w-full"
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
  productionInputRef,
}: {
  profile: FiscalProfile | null;
  companyDocument: string;
  documentKind: IssuerDocumentKind;
  productionInputRef?: RefObject<HTMLInputElement | null>;
}) {
  const queryClient = useQueryClient();
  const update = useUpdateFiscalProfile();
  const [conflict, setConflict] = useState<string | null>(null);
  const [lockedByApi, setLockedByApi] = useState<Locks>({ homologation: false, production: false });
  const [lockMessages, setLockMessages] = useState<Record<Environment, string | null>>({
    homologation: null,
    production: null,
  });
  const seriesWarningId = useId();
  const form = useForm<IssuerInput, unknown, IssuerValues>({
    resolver: zodResolver(
      issuerSchema(
        documentKind,
        profile?.series ?? null,
        lastNumberOf(profile?.next_number),
        lastNumberOf(profile?.next_production_number),
      ),
    ),
    mode: "onTouched",
    defaultValues: inputOf(profile),
  });
  const changingSeries = typedSeriesChanged(useWatch({ control: form.control, name: "series" }), profile);
  const locks: Locks = {
    homologation: !changingSeries && (Boolean(profile?.next_number_locked) || lockedByApi.homologation),
    production: !changingSeries && (Boolean(profile?.next_production_number_locked) || lockedByApi.production),
  };

  const storedProduction = profile?.next_production_number ?? null;
  const storedSeries = profile?.series ?? null;
  const { resetField, getFieldState, getValues } = form;
  useEffect(() => {
    if (getFieldState("last_production_number").isDirty) return;
    if (seriesChanged(parseWholeNumber(getValues("series"), Number.MAX_SAFE_INTEGER), storedSeries)) return;
    const last = lastNumberOf(storedProduction);
    resetField("last_production_number", { defaultValue: last === null ? "" : String(last) });
  }, [storedProduction, storedSeries, resetField, getFieldState, getValues]);

  const onSeriesChange = (typed: string) => {
    const was = typedSeriesChanged(getValues("series"), profile);
    const now = typedSeriesChanged(typed, profile);
    if (was === now) return;
    setLockMessages({ homologation: null, production: null });
    for (const environment of ENVIRONMENTS) {
      const name = LAST_NUMBER_FIELD[environment];
      if (now) {
        form.setValue(name, "", { shouldDirty: true });
        form.clearErrors(name);
      } else {
        resetField(name);
      }
    }
  };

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
    setLockMessages({ homologation: null, production: null });
    const body = changesOf(values, profile, locks);
    if (profile && Object.keys(body).length === 0) {
      form.reset(inputOf(profile));
      return;
    }
    try {
      const saved = await update.mutateAsync(body);
      form.reset(inputOf(saved));
    } catch (error) {
      if (isApiError(error) && error.code === "conflict") setConflict(error.message);
      if (isApiError(error) && error.code === NEXT_NUMBER_LOCKED) {
        const sent = (environment: Environment) => LAST_NUMBER_FIELD[environment] in body;
        setLockedByApi((current) => ({
          homologation: current.homologation || sent("homologation"),
          production: current.production || sent("production"),
        }));
        setLockMessages({
          homologation: sent("homologation") ? error.message : null,
          production: sent("production") ? error.message : null,
        });
        void queryClient.invalidateQueries({ queryKey: fiscalProfileKeys.all });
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
      <FormField
        control={form.control}
        name="payment_means"
        label={ISSUER_TEXTS.paymentMeans}
        description={ISSUER_TEXTS.paymentMeansHelp}
        render={({ field, controlProps }) => {
          const means = asPaymentMeans(field.value);
          return (
            <Select
              value={means ?? ""}
              onValueChange={(value) => field.onChange(value)}
              onOpenChange={(open) => {
                if (!open) field.onBlur();
              }}
            >
              <SelectTrigger
                {...controlProps}
                aria-required={undefined}
                ref={field.ref}
                className="w-full max-md:h-11 md:max-w-xs"
              >
                <SelectValue placeholder={ISSUER_TEXTS.paymentMeansPlaceholder}>
                  {means ? PAYMENT_MEANS_LABELS[means] : null}
                </SelectValue>
              </SelectTrigger>
              <SelectContent position="popper" align="start">
                {PAYMENT_MEANS.map((value) => (
                  <SelectItem key={value} value={value}>
                    {PAYMENT_MEANS_LABELS[value]}
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
          );
        }}
      />
      <FieldSet className="gap-3">
        <FieldLegend variant="label">{ISSUER_TEXTS.address}</FieldLegend>
        <AddressFields control={form.control} name="address" />
      </FieldSet>
      <FormField
        control={form.control}
        name="series"
        label={NUMBERING_TEXTS.series}
        render={({ field, controlProps }) => (
          <Input
            {...controlProps}
            aria-required={undefined}
            {...field}
            aria-describedby={
              changingSeries
                ? [controlProps["aria-describedby"], seriesWarningId].filter(Boolean).join(" ")
                : controlProps["aria-describedby"]
            }
            onChange={(event) => {
              const typed = onlyDigits(event.target.value);
              onSeriesChange(typed);
              field.onChange(typed);
            }}
            inputMode="numeric"
            autoComplete="off"
            maxLength={3}
            className="max-w-32 tabular-nums max-md:max-w-none"
          />
        )}
      />
      <div aria-live="polite">
        {changingSeries && storedSeries !== null ? (
          <Alert variant="warning" role="status" id={seriesWarningId}>
            <TriangleAlert aria-hidden="true" />
            <AlertDescription>{seriesChangeText(storedSeries)}</AlertDescription>
          </Alert>
        ) : null}
      </div>
      <div className="grid gap-4 md:grid-cols-2">
        <LastNumberField
          control={form.control}
          environment="homologation"
          locked={locks.homologation}
          next={profile?.next_number ?? null}
          lockMessage={lockMessages.homologation}
        />
        <LastNumberField
          control={form.control}
          environment="production"
          locked={locks.production}
          next={profile?.next_production_number ?? null}
          lockMessage={lockMessages.production}
          inputRef={productionInputRef}
        />
      </div>
      <SaveButton />
    </Form>
  );
}
