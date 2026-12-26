"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { Info, Plus, Trash2 } from "lucide-react";
import { useEffect, useId, useRef, useState, type FormEvent } from "react";
import { Controller, useFieldArray, useForm, useWatch, type Control } from "react-hook-form";

import { CANCEL_LABEL } from "@/components/shared/confirm-dialog";
import { Form } from "@/components/shared/form";
import { FormField } from "@/components/shared/form-field";
import { MonthInput } from "@/components/shared/month-input";
import { NumberTextInput } from "@/components/shared/number-text-input";
import { PercentInput } from "@/components/shared/percent-input";
import { RadioField } from "@/components/shared/radio-field";
import { SubmitButton } from "@/components/shared/submit-button";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import {
  Dialog,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { FieldDescription, FieldLegend, FieldSet } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { addMonths, formatYearMonth } from "@/lib/month";
import { rateHundredths } from "@/lib/percent";
import { errorMessage, isApiError } from "@/lib/api/api-error";
import { notify } from "@/lib/notify";
import { useReturnFocus } from "@/lib/use-return-focus";

import {
  useChargeProfiles,
  useCreateChargeProfile,
  useSupersedeChargeProfile,
  type ChargeProfile,
} from "../api/charge-profiles";
import type { ChargeRatesBody, ThirdPartyEntity } from "../api/types";
import { competenceDate, formatCompetence, monthOf } from "../lib/competence";
import {
  EMPLOYER_TYPES,
  EMPLOYER_TYPE_LABELS,
  TAX_REGIMES,
  TAX_REGIME_LABELS,
  THIRD_PARTY_ENTITIES,
  THIRD_PARTY_LABELS,
} from "../lib/labels";
import { FAP_DEFAULT, fapText, formatRate, rateText } from "../lib/rates";
import {
  chargeProfileSchema,
  type ChargeProfileInput,
  type ChargeProfileValues,
} from "../schemas/charge-profile-schema";
import { isConflict } from "../lib/conflict";
import { ConflictAlert } from "./conflict-alert";

export const CHARGE_PROFILE_DIALOG_TEXTS = {
  createTitle: "Nova vigência",
  editTitle: (month: string) => `Editar a vigência de ${month}`,
  saved: "Perfil de encargos salvo.",
  validFromHelp: "A vigência anterior termina no mês anterior a este.",
  employerTypeHelp: "Define quais contribuições o empregador paga na folha.",
  fpasHelp: "Código do FPAS que o contador usa (604, 515…).",
  inssHelp: "0% quando o INSS patronal é substituído por uma contribuição sobre a receita.",
  funruralLabel: "INSS patronal substituído por contribuição sobre a receita (Funrural)",
  funruralHelp:
    "Marque para o produtor rural pessoa física: o INSS patronal da folha é 0% e o Funrural é pago na venda da safra.",
  ratHelp: "Alíquota do RAT pelo CNAE.",
  fapHelp: "Fator Acidentário de Prevenção. Multiplica o RAT.",
  thirdPartiesHelp: "Some as entidades. O total é o que entra no cálculo.",
  addEntity: "Adicionar entidade",
  removeEntity: "Remover",
  thirdPartiesTotal: (total: string) => `Total de terceiros: ${total}`,
  editNotice: (from: string, to: string | null) =>
    to
      ? `Esta mudança vale para ${from} a ${to} e muda a estimativa desses meses. As folhas lançadas não mudam.`
      : `Esta mudança vale para ${from} em diante e muda a estimativa desses meses. As folhas lançadas não mudam.`,
};

const API_ERRORS: ApiErrorOptions<ChargeProfileInput> = {
  codes: { profile_confirmed: "alert", conflict: "none", profile_superseded: "none" },
};

function stopOuterSubmit(event: FormEvent) {
  event.stopPropagation();
}

function defaultsFrom(source: ChargeProfile | null, validFrom: string): ChargeProfileInput {
  if (!source) {
    return {
      valid_from: validFrom,
      employer_type: null,
      tax_regime: "",
      fpas: "",
      employer_inss_rate: null,
      funrural: false,
      rat_rate: null,
      fap_factor: fapText(FAP_DEFAULT),
      third_parties: [{ entity: "", rate: null }],
      fgts_rate: "8.00",
    };
  }
  return {
    valid_from: validFrom,
    employer_type: source.employer_type,
    tax_regime: source.tax_regime,
    fpas: source.fpas,
    employer_inss_rate: rateText(source.employer_inss_rate),
    funrural: source.inss_substitution === "funrural",
    rat_rate: rateText(source.rat_rate),
    fap_factor: fapText(source.fap_factor),
    third_parties: source.third_parties.map((line) => ({ entity: line.entity, rate: rateText(line.rate) })),
    fgts_rate: rateText(source.fgts_rate),
  };
}

function ratesBody(values: ChargeProfileValues, source: ChargeProfile | null): ChargeRatesBody {
  return {
    employer_type: values.employer_type,
    tax_regime: values.tax_regime,
    fpas: values.fpas,
    employer_inss_rate: values.funrural ? 0 : values.employer_inss_rate,
    rat_rate: values.rat_rate,
    fap_factor: values.fap_factor,
    fgts_rate: values.fgts_rate,
    fgts_rounding: source?.fgts_rounding ?? "truncate",
    inss_substitution: values.funrural ? "funrural" : null,
    third_parties: values.third_parties.map((line) => ({ entity: line.entity, rate: line.rate })),
    notes: source?.notes ?? null,
  };
}

function ThirdPartiesTotal({ control }: { control: Control<ChargeProfileInput, unknown, ChargeProfileValues> }) {
  const lines = useWatch({ control, name: "third_parties" });
  const total = lines.reduce((sum, line) => {
    const value = typeof line.rate === "string" ? rateHundredths(line.rate) : null;
    return sum + (value ?? 0);
  }, 0);
  return (
    <p role="status" aria-live="polite" className="text-sm font-medium tabular-nums">
      {CHARGE_PROFILE_DIALOG_TEXTS.thirdPartiesTotal(formatRate(total))}
    </p>
  );
}

function ThirdParties({ control }: { control: Control<ChargeProfileInput, unknown, ChargeProfileValues> }) {
  const { fields, append, remove } = useFieldArray({ control, name: "third_parties" });
  const addButton = useRef<HTMLButtonElement>(null);
  const nameRefs = useRef<(HTMLButtonElement | null)[]>([]);
  const focusIndex = useRef<number | null>(null);

  useEffect(() => {
    if (focusIndex.current === null) return;
    const target = focusIndex.current < 0 ? addButton.current : nameRefs.current[focusIndex.current];
    focusIndex.current = null;
    target?.focus();
  }, [fields.length]);

  return (
    <FieldSet className="gap-3">
      <FieldLegend variant="label">Terceiros</FieldLegend>
      <FieldDescription>{CHARGE_PROFILE_DIALOG_TEXTS.thirdPartiesHelp}</FieldDescription>
      <ul className="flex flex-col gap-3">
        {fields.map((item, index) => (
          <li key={item.id} className="grid grid-cols-1 gap-2 sm:grid-cols-[1fr_8rem_auto] sm:items-start">
            <FormField
              control={control}
              name={`third_parties.${index}.entity`}
              label={`Entidade ${index + 1}`}
              render={({ field, controlProps }) => (
                <Select
                  value={field.value}
                  onValueChange={field.onChange}
                  onOpenChange={(open) => {
                    if (!open) field.onBlur();
                  }}
                >
                  <SelectTrigger
                    {...controlProps}
                    ref={(element) => {
                      field.ref(element);
                      nameRefs.current[index] = element;
                    }}
                    className="w-full max-md:h-11"
                  >
                    <SelectValue placeholder="Escolha a entidade">
                      {field.value ? THIRD_PARTY_LABELS[field.value as ThirdPartyEntity] : null}
                    </SelectValue>
                  </SelectTrigger>
                  <SelectContent position="popper" align="start">
                    {THIRD_PARTY_ENTITIES.map((entity) => (
                      <SelectItem key={entity} value={entity}>
                        {THIRD_PARTY_LABELS[entity]}
                      </SelectItem>
                    ))}
                  </SelectContent>
                </Select>
              )}
            />
            <FormField
              control={control}
              name={`third_parties.${index}.rate`}
              label={`Percentual da entidade ${index + 1}`}
              render={({ field, controlProps }) => (
                <PercentInput {...controlProps} ref={field.ref} value={field.value} onChange={field.onChange} onBlur={field.onBlur} />
              )}
            />
            <Button
              type="button"
              variant="ghost"
              className="sm:mt-6"
              disabled={fields.length === 1}
              aria-label={`${CHARGE_PROFILE_DIALOG_TEXTS.removeEntity} a entidade ${index + 1}`}
              onClick={() => {
                focusIndex.current = index > 0 ? index - 1 : -1;
                remove(index);
              }}
            >
              <Trash2 aria-hidden="true" />
              {CHARGE_PROFILE_DIALOG_TEXTS.removeEntity}
            </Button>
          </li>
        ))}
      </ul>
      <div>
        <Button
          ref={addButton}
          type="button"
          variant="outline"
          onClick={() => {
            focusIndex.current = fields.length;
            append({ entity: "", rate: null });
          }}
        >
          <Plus aria-hidden="true" />
          {CHARGE_PROFILE_DIALOG_TEXTS.addEntity}
        </Button>
      </div>
      <ThirdPartiesTotal control={control} />
    </FieldSet>
  );
}

function isStale(error: unknown): boolean {
  return isConflict(error) || (isApiError(error) && error.code === "profile_superseded");
}

function ProfileForm({
  editing: opened,
  source,
  latestStart,
  onSaved,
  onCancel,
}: {
  editing: ChargeProfile | null;
  source: ChargeProfile | null;
  latestStart: string | null;
  onSaved: () => void;
  onCancel: () => void;
}) {
  const create = useCreateChargeProfile();
  const supersede = useSupersedeChargeProfile();
  const profiles = useChargeProfiles();
  const [editing, setEditing] = useState(opened);
  const [conflict, setConflict] = useState<string | null>(null);
  const [refreshing, setRefreshing] = useState(false);
  const validFrom = editing ? monthOf(editing.valid_from) : latestStart ? addMonths(latestStart, 1) : "";
  const form = useForm<ChargeProfileInput, unknown, ChargeProfileValues>({
    resolver: zodResolver(chargeProfileSchema({ latestStart: editing ? null : latestStart })),
    mode: "onTouched",
    defaultValues: defaultsFrom(editing ?? source, validFrom),
  });
  const funrural = useWatch({ control: form.control, name: "funrural" });
  const funruralHelpId = useId();

  useEffect(() => {
    form.setFocus(editing ? "employer_type" : "valid_from");
  }, [form, editing]);

  const onSubmit = async (values: ChargeProfileValues) => {
    const body = ratesBody(values, editing ?? source);
    setConflict(null);
    try {
      if (editing) {
        await supersede.mutateAsync({ id: editing.id, body });
      } else {
        await create.mutateAsync({ ...body, valid_from: competenceDate(values.valid_from) });
      }
    } catch (error) {
      if (editing && isStale(error)) setConflict(errorMessage(error));
      throw error;
    }
    notify.success(CHARGE_PROFILE_DIALOG_TEXTS.saved);
    onSaved();
  };

  const refresh = async () => {
    if (!editing) return;
    setRefreshing(true);
    const result = await profiles.refetch();
    setRefreshing(false);
    if (result.error) {
      notify.error(errorMessage(result.error));
      return;
    }
    const fresh = result.data?.find((each) => !each.superseded && each.valid_from === editing.valid_from);
    if (!fresh) return;
    setEditing(fresh);
    setConflict(null);
    form.reset(defaultsFrom(fresh, monthOf(fresh.valid_from)));
  };

  return (
    <Form form={form} onSubmit={onSubmit} apiErrors={API_ERRORS} warnOnLeave={false} className="gap-5">
      {conflict ? <ConflictAlert message={conflict} onRefresh={() => void refresh()} refreshing={refreshing} /> : null}
      {editing ? (
        <Alert variant="info" role="status">
          <Info aria-hidden="true" />
          <AlertDescription>
            {CHARGE_PROFILE_DIALOG_TEXTS.editNotice(
              formatCompetence(editing.valid_from),
              editing.valid_to ? formatCompetence(editing.valid_to) : null,
            )}
          </AlertDescription>
        </Alert>
      ) : null}
      <FormField
        control={form.control}
        name="valid_from"
        label="Vale a partir de"
        description={CHARGE_PROFILE_DIALOG_TEXTS.validFromHelp}
        render={({ field, controlProps }) =>
          editing ? (
            <Input {...controlProps} ref={field.ref} value={formatYearMonth(field.value)} readOnly />
          ) : (
            <MonthInput
              {...controlProps}
              ref={field.ref}
              className="w-40"
              value={field.value}
              onChange={field.onChange}
              onBlur={field.onBlur}
            />
          )
        }
      />
      <RadioField
        control={form.control}
        name="employer_type"
        legend="Tipo de empregador"
        description={CHARGE_PROFILE_DIALOG_TEXTS.employerTypeHelp}
        options={EMPLOYER_TYPES.map((type) => ({ value: type, label: EMPLOYER_TYPE_LABELS[type] }))}
        className="sm:grid-cols-2"
      />
      <FormField
        control={form.control}
        name="tax_regime"
        label="Regime tributário"
        render={({ field, controlProps }) => (
          <Select
            value={field.value}
            onValueChange={field.onChange}
            onOpenChange={(open) => {
              if (!open) field.onBlur();
            }}
          >
            <SelectTrigger {...controlProps} ref={field.ref} className="w-full max-md:h-11">
              <SelectValue placeholder="Escolha o regime">
                {field.value ? TAX_REGIME_LABELS[field.value as keyof typeof TAX_REGIME_LABELS] : null}
              </SelectValue>
            </SelectTrigger>
            <SelectContent position="popper" align="start">
              {TAX_REGIMES.map((regime) => (
                <SelectItem key={regime} value={regime}>
                  {TAX_REGIME_LABELS[regime]}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
        )}
      />
      <FormField
        control={form.control}
        name="fpas"
        label="FPAS"
        description={CHARGE_PROFILE_DIALOG_TEXTS.fpasHelp}
        render={({ field, controlProps }) => (
          <Input
            {...controlProps}
            {...field}
            inputMode="numeric"
            autoComplete="off"
            maxLength={3}
            className="w-24 tabular-nums"
            onChange={(event) => field.onChange(event.target.value.replace(/\D/g, ""))}
          />
        )}
      />
      <FieldSet className="gap-4">
        <FieldLegend>Contribuições</FieldLegend>
        <FormField
          control={form.control}
          name="employer_inss_rate"
          label="INSS patronal"
          description={CHARGE_PROFILE_DIALOG_TEXTS.inssHelp}
          render={({ field, controlProps }) => (
            <PercentInput
              {...controlProps}
              ref={field.ref}
              className="w-36"
              value={funrural ? "0.00" : field.value}
              readOnly={funrural}
              onChange={field.onChange}
              onBlur={field.onBlur}
            />
          )}
        />
        <Controller
          control={form.control}
          name="funrural"
          render={({ field }) => (
            <div className="flex flex-col gap-1">
              <label className="flex min-h-11 cursor-pointer items-start gap-2 text-sm md:min-h-9">
                <Checkbox
                  ref={field.ref}
                  className="mt-0.5"
                  aria-describedby={funruralHelpId}
                  checked={field.value}
                  onBlur={field.onBlur}
                  onCheckedChange={(checked) => {
                    field.onChange(checked === true);
                    if (checked === true) form.setValue("employer_inss_rate", "0.00");
                  }}
                />
                {CHARGE_PROFILE_DIALOG_TEXTS.funruralLabel}
              </label>
              <FieldDescription id={funruralHelpId}>{CHARGE_PROFILE_DIALOG_TEXTS.funruralHelp}</FieldDescription>
            </div>
          )}
        />
        <FormField
          control={form.control}
          name="rat_rate"
          label="RAT"
          description={CHARGE_PROFILE_DIALOG_TEXTS.ratHelp}
          render={({ field, controlProps }) => (
            <PercentInput {...controlProps} ref={field.ref} className="w-36" value={field.value} onChange={field.onChange} onBlur={field.onBlur} />
          )}
        />
        <FormField
          control={form.control}
          name="fap_factor"
          label="Fator FAP"
          description={CHARGE_PROFILE_DIALOG_TEXTS.fapHelp}
          render={({ field, controlProps }) => (
            <NumberTextInput
              {...controlProps}
              {...field}
              inputMode="decimal"
              className="w-36 text-right tabular-nums"
              sanitize={(text) => text.replace(/[^\d.,]/g, "")}
              onChange={field.onChange}
            />
          )}
        />
        <ThirdParties control={form.control} />
        <FormField
          control={form.control}
          name="fgts_rate"
          label="FGTS"
          render={({ field, controlProps }) => (
            <PercentInput {...controlProps} ref={field.ref} className="w-36" value={field.value} onChange={field.onChange} onBlur={field.onBlur} />
          )}
        />
      </FieldSet>
      <DialogFooter>
        <Button type="button" variant="outline" onClick={onCancel}>
          {CANCEL_LABEL}
        </Button>
        <SubmitButton pendingLabel="Salvando…">Salvar</SubmitButton>
      </DialogFooter>
    </Form>
  );
}

export type ChargeProfileDialogProps = {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  editing: ChargeProfile | null;
  source: ChargeProfile | null;
  latestStart: string | null;
};

export function ChargeProfileDialog({ open, onOpenChange, editing, source, latestStart }: ChargeProfileDialogProps) {
  const returnFocus = useReturnFocus();
  const title = editing
    ? CHARGE_PROFILE_DIALOG_TEXTS.editTitle(formatCompetence(editing.valid_from))
    : CHARGE_PROFILE_DIALOG_TEXTS.createTitle;

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent
        className="max-h-svh overflow-y-auto sm:max-h-[90svh] sm:max-w-2xl"
        onOpenAutoFocus={returnFocus.onOpenAutoFocus}
        onCloseAutoFocus={returnFocus.onCloseAutoFocus}
        aria-describedby={undefined}
        onSubmit={stopOuterSubmit}
      >
        <DialogHeader>
          <DialogTitle>{title}</DialogTitle>
        </DialogHeader>
        {open ? (
          <ProfileForm
            editing={editing}
            source={source}
            latestStart={latestStart}
            onSaved={() => onOpenChange(false)}
            onCancel={() => onOpenChange(false)}
          />
        ) : null}
      </DialogContent>
    </Dialog>
  );
}
