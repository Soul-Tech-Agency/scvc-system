"use client";

import {
  Banknote,
  Barcode,
  CircleAlert,
  Landmark,
  PenLine,
  QrCode,
  type LucideIcon,
} from "lucide-react";
import { useId, useState, type ReactNode } from "react";
import {
  Controller,
  useFormState,
  useWatch,
  type Control,
  type UseFormReturn,
} from "react-hook-form";

import { DocumentInput } from "@/components/shared/document-input";
import { FieldErrorMessage, FormField } from "@/components/shared/form-field";
import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { PhoneInput } from "@/components/shared/phone-input";
import type { StepDefinition } from "@/components/shared/step-form";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Checkbox } from "@/components/ui/checkbox";
import { FieldDescription, FieldLegend, FieldSet } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { RadioGroup, RadioGroupItem } from "@/components/ui/radio-group";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import { Textarea } from "@/components/ui/textarea";
import {
  BANK_ACCOUNT_KINDS,
  BANK_ACCOUNT_KIND_LABELS,
  PAYMENT_METHODS,
  PAYMENT_METHOD_LABELS,
  PIX_KEY_TYPES,
  PIX_KEY_TYPE_LABELS,
  paymentMethodLabel,
  type PaymentMethod,
  type PixKeyType,
} from "@/lib/payment-accounts";
import { cn } from "@/lib/utils";

import type {
  PaymentAccountInput,
  PaymentAccountValues,
} from "../schemas/payment-account-schema";
import {
  BECOMES_PRIMARY_LINE,
  FIELD_LABELS,
  FIRST_ACCOUNT_LINE,
  IS_PRIMARY_LINE,
  KEY_CLEARED_STATUS,
  KEY_HELP,
  METHOD_EXPLANATIONS,
  METHOD_FIXED_LINE,
  NOTES_PLACEHOLDER,
  OTHER_HOLDER_LABEL,
  OWNERS_NOTICE_FORM,
  STEP_TITLES,
  methodChangeText,
  partnerHolderLabel,
  unknownFirstLine,
} from "./payment-account-labels";

export type PaymentAccountForm = UseFormReturn<
  PaymentAccountInput,
  unknown,
  PaymentAccountValues
>;

type FormControl = Control<PaymentAccountInput, unknown, PaymentAccountValues>;

export type PrimaryMode = "first" | "choose" | "unknown" | "current";

export const EXISTS_CODE = "payment_account_exists";

const METHOD_ICONS: Readonly<Record<PaymentMethod, LucideIcon>> = {
  pix: QrCode,
  bank_account: Landmark,
  boleto: Barcode,
  check: PenLine,
  cash: Banknote,
};

type ChoiceOption = { value: string; label: string; icon?: LucideIcon };

const METHOD_OPTIONS: readonly ChoiceOption[] = PAYMENT_METHODS.map((method) => ({
  value: method,
  label: PAYMENT_METHOD_LABELS[method],
  icon: METHOD_ICONS[method],
}));

const ACCOUNT_KIND_OPTIONS: readonly ChoiceOption[] = BANK_ACCOUNT_KINDS.map((kind) => ({
  value: kind,
  label: BANK_ACCOUNT_KIND_LABELS[kind],
}));

const METHOD_FIELDS = [
  "method",
  "pix_key_type",
  "pix_key",
  "bank_code",
  "branch",
  "number",
  "account_kind",
] as const;

const HOLDER_FIELDS = [
  "holder_kind",
  "holder_name",
  "holder_document",
  "notes",
  "primary",
] as const;

function asPaymentMethod(value: string): PaymentMethod | null {
  return PAYMENT_METHODS.find((method) => method === value) ?? null;
}

function asPixKeyType(value: string): PixKeyType | null {
  return PIX_KEY_TYPES.find((type) => type === value) ?? null;
}

function ChoiceItem({
  option,
  invalid,
  describedBy,
}: {
  option: ChoiceOption;
  invalid: boolean;
  describedBy: string | undefined;
}) {
  const id = useId();
  const Icon = option.icon;
  return (
    <label
      htmlFor={id}
      className="flex min-h-11 cursor-pointer items-center gap-3 rounded-lg border border-input px-3 py-2 transition-colors has-data-checked:border-primary has-data-checked:bg-accent has-[:focus-visible]:ring-2 has-[:focus-visible]:ring-ring has-[:focus-visible]:ring-offset-2 has-[:focus-visible]:ring-offset-background"
    >
      <RadioGroupItem
        id={id}
        value={option.value}
        aria-invalid={invalid || undefined}
        aria-describedby={describedBy}
      />
      {Icon ? <Icon aria-hidden="true" className="size-4 shrink-0 text-muted-foreground" /> : null}
      <span className="min-w-0 text-sm font-medium wrap-anywhere">{option.label}</span>
    </label>
  );
}

function ChoiceField({
  control,
  name,
  legend,
  options,
  description,
  hideError = false,
  onValueChange,
  className,
}: {
  control: FormControl;
  name: "method" | "account_kind" | "holder_kind";
  legend: string;
  options: readonly ChoiceOption[];
  description?: ReactNode;
  hideError?: boolean;
  onValueChange?: (value: string) => void;
  className?: string;
}) {
  const id = useId();
  const errorId = `${id}-error`;
  const descriptionId = `${id}-description`;
  return (
    <Controller
      control={control}
      name={name}
      render={({ field, fieldState }) => {
        const message = hideError ? undefined : fieldState.error?.message;
        const describedBy =
          [message ? errorId : null, description ? descriptionId : null]
            .filter(Boolean)
            .join(" ") || undefined;
        return (
          <FieldSet data-invalid={message ? true : undefined} className="gap-0">
            <FieldLegend variant="label">{legend}</FieldLegend>
            <RadioGroup
              ref={field.ref}
              name={field.name}
              value={field.value}
              onValueChange={(value) => {
                field.onChange(value);
                field.onBlur();
                onValueChange?.(value);
              }}
              className={cn("grid gap-2", className)}
            >
              {options.map((option) => (
                <ChoiceItem
                  key={option.value}
                  option={option}
                  invalid={Boolean(message)}
                  describedBy={describedBy}
                />
              ))}
            </RadioGroup>
            {message ? (
              <div className="mt-2">
                <FieldErrorMessage id={errorId} message={message} />
              </div>
            ) : null}
            {description ? (
              <FieldDescription id={descriptionId} className="mt-2">
                {description}
              </FieldDescription>
            ) : null}
          </FieldSet>
        );
      }}
    />
  );
}

function PixKeyField({ control, keyType }: { control: FormControl; keyType: PixKeyType }) {
  return (
    <FormField
      control={control}
      name="pix_key"
      label={FIELD_LABELS.key}
      description={KEY_HELP[keyType]}
      render={({ field, controlProps }) => {
        const props = {
          ...controlProps,
          name: field.name,
          ref: field.ref,
          value: field.value,
          onBlur: field.onBlur,
        };
        if (keyType === "document") {
          return <DocumentInput {...props} onChange={field.onChange} />;
        }
        if (keyType === "phone") {
          return <PhoneInput {...props} onChange={field.onChange} autoComplete="off" />;
        }
        if (keyType === "email") {
          return (
            <Input
              {...props}
              type="email"
              inputMode="email"
              autoComplete="off"
              autoCapitalize="none"
              spellCheck={false}
              onChange={(event) => field.onChange(event.target.value)}
            />
          );
        }
        return (
          <Input
            {...props}
            type="text"
            autoComplete="off"
            autoCapitalize="none"
            spellCheck={false}
            onChange={(event) => field.onChange(event.target.value)}
            className="font-mono"
          />
        );
      }}
    />
  );
}

function PixFields({
  form,
  onStatus,
}: {
  form: PaymentAccountForm;
  onStatus: (text: string) => void;
}) {
  const keyType = useWatch({ control: form.control, name: "pix_key_type" });
  return (
    <>
      <FormField
        control={form.control}
        name="pix_key_type"
        label={FIELD_LABELS.keyType}
        render={({ field, controlProps }) => (
          <Select
            value={field.value}
            onValueChange={(value) => {
              const next = asPixKeyType(value);
              if (!next || next === field.value) return;
              const hadKey = form.getValues("pix_key") !== "";
              field.onChange(next);
              form.setValue("pix_key", "", { shouldDirty: true });
              form.clearErrors("pix_key");
              if (hadKey) onStatus(KEY_CLEARED_STATUS);
            }}
            onOpenChange={(open) => {
              if (!open) field.onBlur();
            }}
          >
            <SelectTrigger {...controlProps} ref={field.ref} className="w-full md:max-w-64">
              <SelectValue>{keyType ? PIX_KEY_TYPE_LABELS[keyType] : null}</SelectValue>
            </SelectTrigger>
            <SelectContent position="popper" align="start">
              {PIX_KEY_TYPES.map((type) => (
                <SelectItem key={type} value={type}>
                  {PIX_KEY_TYPE_LABELS[type]}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
        )}
      />
      {keyType ? <PixKeyField control={form.control} keyType={keyType} /> : null}
    </>
  );
}

function BankFields({ control }: { control: FormControl }) {
  return (
    <>
      <div className="grid gap-4 md:grid-cols-3">
        <FormField
          control={control}
          name="bank_code"
          label={FIELD_LABELS.bankCode}
          render={({ field, controlProps }) => (
            <Input
              {...controlProps}
              {...field}
              type="text"
              inputMode="numeric"
              autoComplete="off"
              placeholder="001"
              className="max-w-32"
            />
          )}
        />
        <FormField
          control={control}
          name="branch"
          label={FIELD_LABELS.branch}
          render={({ field, controlProps }) => (
            <Input
              {...controlProps}
              {...field}
              type="text"
              inputMode="text"
              autoComplete="off"
              className="tabular-nums"
            />
          )}
        />
        <FormField
          control={control}
          name="number"
          label={FIELD_LABELS.number}
          render={({ field, controlProps }) => (
            <Input
              {...controlProps}
              {...field}
              type="text"
              inputMode="text"
              autoComplete="off"
              className="tabular-nums"
            />
          )}
        />
      </div>
      <ChoiceField
        control={control}
        name="account_kind"
        legend={FIELD_LABELS.accountKind}
        options={ACCOUNT_KIND_OPTIONS}
        className="grid-cols-2 md:max-w-sm"
      />
    </>
  );
}

function ExistsAlert({ control }: { control: FormControl }) {
  const { errors } = useFormState({ control, name: "method" });
  const error = errors.method;
  if (error?.type !== EXISTS_CODE || !error.message) return null;
  return (
    <Alert variant="destructive" role="alert" tabIndex={-1} data-invalid="true">
      <CircleAlert aria-hidden="true" />
      <AlertDescription>{error.message}</AlertDescription>
    </Alert>
  );
}

function MethodStep({ form, mode }: { form: PaymentAccountForm; mode: "new" | "edit" }) {
  const method = useWatch({ control: form.control, name: "method" });
  const { errors } = useFormState({ control: form.control, name: "method" });
  const [status, setStatus] = useState("");
  const announce = (text: string) =>
    setStatus((previous) => (previous === text ? `${text} ` : text));
  const exists = errors.method?.type === EXISTS_CODE;

  return (
    <>
      {mode === "new" ? (
        <>
          <ExistsAlert control={form.control} />
          <ChoiceField
            control={form.control}
            name="method"
            legend={FIELD_LABELS.method}
            options={METHOD_OPTIONS}
            description={method ? METHOD_EXPLANATIONS[method] : undefined}
            hideError={exists}
            onValueChange={(value) => {
              const next = asPaymentMethod(value);
              if (next) announce(methodChangeText(method, next));
            }}
            className="grid-cols-2 md:grid-cols-1"
          />
        </>
      ) : (
        <div className="flex flex-col gap-2">
          <LabeledValueList>
            <LabeledValue label={FIELD_LABELS.method} value={paymentMethodLabel(method)} />
          </LabeledValueList>
          <p className="text-sm text-muted-foreground">{METHOD_FIXED_LINE}</p>
        </div>
      )}
      {method === "pix" ? <PixFields form={form} onStatus={announce} /> : null}
      {method === "bank_account" ? <BankFields control={form.control} /> : null}
      <p role="status" aria-live="polite" className="sr-only">
        {status}
      </p>
    </>
  );
}

function PrimaryField({
  control,
  mode,
  label,
  partnerName,
}: {
  control: FormControl;
  mode: PrimaryMode;
  label: string;
  partnerName: string;
}) {
  const id = useId();
  const lineId = `${id}-line`;
  if (mode === "current") {
    return <p className="text-sm text-muted-foreground">{IS_PRIMARY_LINE}</p>;
  }
  if (mode === "first") {
    return (
      <div className="flex flex-col gap-1">
        <label className="flex min-h-11 items-center gap-2 text-sm md:min-h-9">
          <Checkbox checked disabled aria-describedby={lineId} />
          {label}
        </label>
        <p id={lineId} className="text-sm text-muted-foreground">
          {FIRST_ACCOUNT_LINE}
        </p>
      </div>
    );
  }
  return (
    <Controller
      control={control}
      name="primary"
      render={({ field }) => {
        const line =
          mode === "unknown"
            ? unknownFirstLine(partnerName)
            : field.value
              ? BECOMES_PRIMARY_LINE
              : null;
        return (
          <div className="flex flex-col gap-1">
            <label className="flex min-h-11 cursor-pointer items-center gap-2 text-sm md:min-h-9">
              <Checkbox
                ref={field.ref}
                checked={field.value}
                aria-describedby={line ? lineId : undefined}
                onBlur={field.onBlur}
                onCheckedChange={(checked) => field.onChange(checked === true)}
              />
              {label}
            </label>
            {line ? (
              <p id={lineId} className="text-sm text-muted-foreground">
                {line}
              </p>
            ) : null}
          </div>
        );
      }}
    />
  );
}

function HolderStep({
  form,
  partnerName,
  primary,
  primaryLabel,
  mode,
}: {
  form: PaymentAccountForm;
  partnerName: string;
  primary: PrimaryMode;
  primaryLabel: string;
  mode: "new" | "edit";
}) {
  const holderKind = useWatch({ control: form.control, name: "holder_kind" });
  const options: readonly ChoiceOption[] = [
    { value: "partner", label: partnerHolderLabel(partnerName) },
    { value: "other", label: OTHER_HOLDER_LABEL },
  ];
  return (
    <>
      <ChoiceField
        control={form.control}
        name="holder_kind"
        legend={FIELD_LABELS.holderKind}
        options={options}
        className="md:grid-cols-2"
      />
      {holderKind === "other" ? (
        <div className="grid gap-4 md:grid-cols-2">
          <FormField
            control={form.control}
            name="holder_name"
            label={FIELD_LABELS.holderName}
            render={({ field, controlProps }) => (
              <Input {...controlProps} {...field} type="text" autoComplete="off" />
            )}
          />
          <FormField
            control={form.control}
            name="holder_document"
            label={FIELD_LABELS.holderDocument}
            render={({ field, controlProps }) => <DocumentInput {...controlProps} {...field} />}
          />
        </div>
      ) : null}
      <FormField
        control={form.control}
        name="notes"
        label={FIELD_LABELS.notes}
        optional
        render={({ field, controlProps }) => (
          <Textarea {...controlProps} {...field} rows={2} placeholder={NOTES_PLACEHOLDER} />
        )}
      />
      <PrimaryField
        control={form.control}
        mode={primary}
        label={primaryLabel}
        partnerName={partnerName}
      />
      {mode === "new" ? (
        <p className="text-sm text-muted-foreground">{OWNERS_NOTICE_FORM}</p>
      ) : null}
    </>
  );
}

export function paymentAccountSteps(
  form: PaymentAccountForm,
  options: {
    mode: "new" | "edit";
    partnerName: string;
    primary: PrimaryMode;
    primaryLabel: string;
  },
): StepDefinition<PaymentAccountInput>[] {
  return [
    {
      id: "forma",
      title: STEP_TITLES.method,
      fields: METHOD_FIELDS,
      sensitive: [
        { name: "pix_key", label: FIELD_LABELS.key },
        { name: "branch", label: FIELD_LABELS.branch },
        { name: "number", label: FIELD_LABELS.number },
      ],
      render: () => <MethodStep form={form} mode={options.mode} />,
    },
    {
      id: "titular",
      title: STEP_TITLES.holder,
      optional: true,
      fields: HOLDER_FIELDS,
      sensitive: [{ name: "holder_document", label: FIELD_LABELS.holderDocument }],
      render: () => (
        <HolderStep
          form={form}
          partnerName={options.partnerName}
          primary={options.primary}
          primaryLabel={options.primaryLabel}
          mode={options.mode}
        />
      ),
    },
  ];
}
