"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useQueryClient } from "@tanstack/react-query";
import { CircleAlert } from "lucide-react";
import { useEffect, useId, useRef, useState, type FormEvent, type ReactNode } from "react";
import { useForm } from "react-hook-form";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { Form } from "@/components/shared/form";
import { FormField } from "@/components/shared/form-field";
import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { NumberTextInput } from "@/components/shared/number-text-input";
import { PartnerCombobox } from "@/components/shared/partner-combobox";
import { PendingButton } from "@/components/shared/pending-button";
import { SubmitButton } from "@/components/shared/submit-button";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { InputGroup, InputGroupAddon, InputGroupText } from "@/components/ui/input-group";
import { Separator } from "@/components/ui/separator";
import { Spinner } from "@/components/ui/spinner";
import { Switch } from "@/components/ui/switch";
import { errorMessage, isApiError, isHandledByTheShell } from "@/lib/api/api-error";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { useCan } from "@/lib/account/active-company-context";
import { notify } from "@/lib/notify";

import { financeSettingsKeys } from "../api/keys";
import { useUpdateFinanceSettings, type FinanceSettings, type UpdateSettingsBody } from "../api/settings";
import {
  MAX_SHAREHOLDERS,
  TERMS_MESSAGES,
  termsFormSchema,
  type TermsFormInput,
  type TermsFormValues,
} from "../schemas/settings-schema";

export const SETTINGS_SECTION_TEXTS = {
  shareholdersTitle: "Sócios",
  shareholdersSentence:
    "O grão guardado para os sócios é da casa, como o da própria companhia: não conta como de terceiros na capacidade de recebimento nem no fechamento de safra.",
  farmShareholdersSentence:
    "O grão guardado para os sócios é da casa, como o da própria companhia: não conta como de terceiros na capacidade de recebimento nem na posição da safra.",
  noShareholders: "Nenhum sócio informado: todo o grão guardado para outras pessoas conta como de terceiros.",
  noShareholdersReadOnly: "Nenhum sócio informado.",
  addShareholder: "Adicionar sócio",
  removedPartner: "Parceiro removido",
  nameUnavailable: "Sócio (nome não disponível)",
  unsaved: "Mudanças ainda não salvas.",
  removedHint: "Tire da lista quem não está mais no cadastro e salve de novo.",
  confirmTitle: "Mudar os sócios?",
  confirmLabel: "Mudar sócios",
  termsTitle: "Prazos de pagamento",
  termsSentence:
    "Servem só para calcular a folga na capacidade de recebimento. Contam de segunda a sexta, sem os feriados nacionais (inclusive Carnaval, Sexta-feira Santa e Corpus Christi).",
  buyer: "Prazo do comprador",
  buyerHelp: "Quantos dias úteis o comprador leva para pagar a companhia.",
  producer: "Prazo do produtor",
  producerHelp: "Quantos dias úteis a companhia leva para pagar o produtor.",
  shortfall: "Prazo da cobrança de isenção",
  shortfallHelp:
    "Proposto como vencimento quando o financeiro aprova uma taxa de retirada a cobrar (isenção excedida). Em branco, vence no dia da aprovação.",
  clearHelp: "Deixe em branco para limpar.",
  termsNote:
    "O painel só calcula a folga quando os dois prazos estão informados. Os prazos não mudam o vencimento das contas.",
  businessDays: "dias úteis",
  notInformed: "Não informado",
  saved: "Alterações salvas.",
  feeFree: "Retiradas de sócios sem taxa",
  feeFreeHelp:
    "Quando ligado, as retiradas dos sócios não pagam a taxa de secagem e limpeza. Vale só para as retiradas registradas depois.",
  feeFreeOn: "Retiradas de sócios sem taxa: ligado.",
  feeFreeOff: "Retiradas de sócios sem taxa: desligado.",
  feeFreeNoShareholders: "Nenhum sócio informado: por enquanto nenhuma retirada sai sem taxa.",
  on: "Ligado",
  off: "Desligado",
};

type Shareholder = FinanceSettings["shareholders"][number];

export const SHAREHOLDERS_SECTION_ID = "socios";
export const TERMS_SECTION_ID = "prazos";

export function useFocusSettingsSection() {
  useEffect(() => {
    const id = window.location.hash.slice(1);
    if (id !== SHAREHOLDERS_SECTION_ID && id !== TERMS_SECTION_ID) return;
    const heading = document.getElementById(`${id}-titulo`);
    heading?.scrollIntoView?.();
    heading?.focus();
  }, []);
}

function nameOf(shareholder: Shareholder): string {
  return shareholder.partner_name ?? SETTINGS_SECTION_TEXTS.removedPartner;
}

function namesText(prefix: [string, string], people: Shareholder[]): string | null {
  if (people.length === 0) return null;
  return `${people.length === 1 ? prefix[0] : prefix[1]} ${people.map(nameOf).join(", ")}.`;
}

export function shareholdersConfirmText(
  stored: Shareholder[],
  next: Shareholder[],
  { grainMerchant }: { grainMerchant: boolean },
): string[] {
  const storedIds = new Set(stored.map((item) => item.partner_id));
  const nextIds = new Set(next.map((item) => item.partner_id));
  const entering = next.filter((item) => !storedIds.has(item.partner_id));
  const leaving = stored.filter((item) => !nextIds.has(item.partner_id));
  const where = grainMerchant
    ? "na conta do que a companhia deve aos produtores, na capacidade de recebimento e na linha Terceiros do fechamento de safra"
    : "na linha Terceiros da posição da safra";
  const consequence =
    leaving.length === 0
      ? "O grão de quem entra passa a contar como da casa."
      : `O grão de quem entra passa a contar como da casa. O grão de quem sai passa a contar como de terceiros: entra ${where}. Os fechamentos de safra que já foram feitos não mudam.`;
  return [
    namesText(["Entra:", "Entram:"], entering),
    namesText(["Sai:", "Saem:"], leaving),
    consequence,
  ].filter((line): line is string => line !== null);
}

function SectionHeading({ id, title, sentence }: { id: string; title: string; sentence: string }) {
  return (
    <>
      <h2 id={`${id}-titulo`} tabIndex={-1} className="text-lg font-semibold outline-none">
        {title}
      </h2>
      <p className="max-w-prose text-sm text-muted-foreground">{sentence}</p>
    </>
  );
}

function sameIds(left: Shareholder[], right: Shareholder[]): boolean {
  return left.length === right.length && left.every((item, index) => item.partner_id === right[index]?.partner_id);
}

function FeeFreeNoShareholders({ settings }: { settings: FinanceSettings }) {
  if (!settings.shareholder_withdrawals_fee_free || settings.shareholders.length > 0) return null;
  return <p className="max-w-prose text-sm text-muted-foreground">{SETTINGS_SECTION_TEXTS.feeFreeNoShareholders}</p>;
}

export function ShareholderFeeFreeSwitch({ settings }: { settings: FinanceSettings }) {
  const update = useUpdateFinanceSettings();
  const id = useId();
  const stored = settings.shareholder_withdrawals_fee_free;
  const pendingValue = update.isPending ? update.variables.shareholder_withdrawals_fee_free : undefined;
  const checked = typeof pendingValue === "boolean" ? pendingValue : stored;

  const toggle = async (next: boolean) => {
    if (update.isPending) return;
    try {
      await update.mutateAsync({ shareholder_withdrawals_fee_free: next });
      notify.success(next ? SETTINGS_SECTION_TEXTS.feeFreeOn : SETTINGS_SECTION_TEXTS.feeFreeOff);
    } catch (error) {
      if (!isHandledByTheShell(error)) notify.error(errorMessage(error));
    }
  };

  return (
    <div className="flex flex-col gap-1">
      <div className="flex items-center justify-between gap-3">
        <label htmlFor={`${id}-switch`} className="text-sm font-medium">
          {SETTINGS_SECTION_TEXTS.feeFree}
        </label>
        <span className="flex min-h-11 items-center gap-2">
          {update.isPending ? <Spinner aria-hidden="true" role={undefined} aria-label={undefined} /> : null}
          <Switch
            id={`${id}-switch`}
            checked={checked}
            aria-describedby={`${id}-help`}
            aria-disabled={update.isPending || undefined}
            onCheckedChange={(next) => void toggle(next)}
          />
        </span>
      </div>
      <p id={`${id}-help`} className="max-w-prose text-sm text-muted-foreground">
        {SETTINGS_SECTION_TEXTS.feeFreeHelp}
      </p>
      <FeeFreeNoShareholders settings={settings} />
    </div>
  );
}

function ShareholderFeeFreeReadOnly({ settings }: { settings: FinanceSettings }) {
  return (
    <div className="flex flex-col gap-1">
      <LabeledValueList>
        <LabeledValue
          label={SETTINGS_SECTION_TEXTS.feeFree}
          value={settings.shareholder_withdrawals_fee_free ? SETTINGS_SECTION_TEXTS.on : SETTINGS_SECTION_TEXTS.off}
        />
      </LabeledValueList>
      <p className="max-w-prose text-sm text-muted-foreground">{SETTINGS_SECTION_TEXTS.feeFreeHelp}</p>
      <FeeFreeNoShareholders settings={settings} />
    </div>
  );
}

export function ShareholdersSection({ settings, grainMerchant }: { settings: FinanceSettings; grainMerchant: boolean }) {
  const stored = settings.shareholders;
  const queryClient = useQueryClient();
  const update = useUpdateFinanceSettings();
  const [list, setList] = useState<Shareholder[]>(stored);
  const [announcement, setAnnouncement] = useState("");
  const [confirming, setConfirming] = useState(false);
  const [fieldError, setFieldError] = useState<string | null>(null);
  const [notFound, setNotFound] = useState<string | null>(null);
  const comboboxRef = useRef<HTMLButtonElement>(null);
  const removeRefs = useRef(new Map<string, HTMLButtonElement>());
  const errorId = useId();
  const dirty = !sameIds(list, stored);
  const atLimit = list.length >= MAX_SHAREHOLDERS;

  const add = (id: string | null, name: string | null) => {
    if (id === null || list.some((item) => item.partner_id === id)) return;
    setList([...list, { partner_id: id, partner_name: name }]);
    setFieldError(null);
    setAnnouncement(`${name ?? SETTINGS_SECTION_TEXTS.removedPartner} entrou na lista. Falta salvar.`);
  };

  const remove = (index: number) => {
    const removed = list[index];
    if (!removed) return;
    const next = list.filter((_, position) => position !== index);
    setList(next);
    setAnnouncement(`${nameOf(removed)} saiu da lista. Falta salvar.`);
    const following = next[index];
    queueMicrotask(() => {
      const target = following ? removeRefs.current.get(following.partner_id) : comboboxRef.current;
      target?.focus();
    });
  };

  const handleSubmit = (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    if (!dirty) return;
    setConfirming(true);
  };

  const save = async () => {
    setNotFound(null);
    try {
      const saved = await update.mutateAsync({ shareholder_ids: list.map((item) => item.partner_id) });
      setList(saved.shareholders);
      notify.success(SETTINGS_SECTION_TEXTS.saved);
    } catch (error) {
      if (isApiError(error) && error.status === 404) {
        setNotFound(error.message);
        void queryClient.invalidateQueries({ queryKey: financeSettingsKeys.all });
        return;
      }
      if (isApiError(error) && error.code === "invalid" && error.field === "shareholder_ids") {
        setFieldError(error.message);
        return;
      }
      throw error;
    }
  };

  return (
    <section className="flex flex-col gap-3">
      <SectionHeading
        id={SHAREHOLDERS_SECTION_ID}
        title={SETTINGS_SECTION_TEXTS.shareholdersTitle}
        sentence={grainMerchant ? SETTINGS_SECTION_TEXTS.shareholdersSentence : SETTINGS_SECTION_TEXTS.farmShareholdersSentence}
      />
      {stored.length === 0 ? (
        <p className="max-w-prose text-sm text-muted-foreground">{SETTINGS_SECTION_TEXTS.noShareholders}</p>
      ) : null}
      {notFound ? (
        <Alert variant="destructive" role="status">
          <CircleAlert aria-hidden="true" />
          <AlertDescription>
            <p>{notFound}</p>
            <p>{SETTINGS_SECTION_TEXTS.removedHint}</p>
          </AlertDescription>
        </Alert>
      ) : null}
      <form onSubmit={handleSubmit} noValidate className="flex flex-col gap-3">
        {list.length > 0 ? (
          <ul className="flex flex-col divide-y rounded-lg border">
            {list.map((item, index) => (
              <li key={item.partner_id} className="flex flex-wrap items-center justify-between gap-2 px-3 py-2">
                <span className={item.partner_name === null ? "text-muted-foreground" : undefined}>{nameOf(item)}</span>
                <Button
                  ref={(element) => {
                    if (element) removeRefs.current.set(item.partner_id, element);
                    else removeRefs.current.delete(item.partner_id);
                  }}
                  type="button"
                  variant="outline"
                  size="sm"
                  className="max-md:h-11"
                  aria-label={`Remover o sócio ${nameOf(item)}`}
                  disabled={update.isPending}
                  onClick={() => remove(index)}
                >
                  Remover
                </Button>
              </li>
            ))}
          </ul>
        ) : null}
        <div className="flex flex-col gap-2">
          <label htmlFor={`${errorId}-combobox`} className="text-sm font-medium">
            {SETTINGS_SECTION_TEXTS.addShareholder}
          </label>
          <PartnerCombobox
            id={`${errorId}-combobox`}
            ref={comboboxRef}
            value={null}
            onChange={(id, record) => add(id, record?.name ?? null)}
            label={SETTINGS_SECTION_TEXTS.addShareholder}
            disabled={update.isPending || atLimit}
            aria-invalid={fieldError ? true : undefined}
            aria-describedby={fieldError || atLimit ? errorId : undefined}
          />
          {fieldError ? (
            <p id={errorId} role="alert" className="text-sm text-destructive">
              {fieldError}
            </p>
          ) : atLimit ? (
            <p id={errorId} className="text-sm text-muted-foreground">
              {TERMS_MESSAGES.shareholders}
            </p>
          ) : null}
        </div>
        <p role="status" aria-live="polite" className="text-sm text-muted-foreground">
          {dirty ? SETTINGS_SECTION_TEXTS.unsaved : ""}
        </p>
        <p role="status" className="sr-only">
          {announcement}
        </p>
        <div className="flex md:justify-end">
          <PendingButton
            type="submit"
            pending={update.isPending}
            pendingLabel="Salvando…"
            disabled={!dirty}
            className="max-md:h-11 max-md:w-full"
          >
            Salvar{" "}<span className="sr-only">sócios</span>
          </PendingButton>
        </div>
      </form>
      <ConfirmDialog
        open={confirming}
        onOpenChange={setConfirming}
        title={SETTINGS_SECTION_TEXTS.confirmTitle}
        description={shareholdersConfirmText(stored, list, { grainMerchant }).map((line) => (
          <span key={line} className="block [&:not(:last-child)]:mb-2">
            {line}
          </span>
        ))}
        confirmLabel={SETTINGS_SECTION_TEXTS.confirmLabel}
        pendingLabel="Salvando…"
        variant="default"
        onConfirm={save}
      />
      {grainMerchant ? (
        <>
          <Separator />
          <ShareholderFeeFreeSwitch settings={settings} />
        </>
      ) : null}
    </section>
  );
}

const TERMS_API_ERRORS: ApiErrorOptions<TermsFormInput> = {
  fields: {
    buyer_payment_business_days: "buyer",
    producer_payment_business_days: "producer",
    shortfall_charge_term_business_days: "shortfall",
  },
};

function termText(days: number | null): string {
  return days === null ? "" : String(days);
}

function digitsOnly(value: string): string {
  return value.replace(/\D/g, "").slice(0, 3);
}

function termLabel(label: string): ReactNode {
  return (
    <>
      {label}
      {" "}<span className="sr-only">em dias úteis</span>
    </>
  );
}

export function TermsSection({ settings }: { settings: FinanceSettings }) {
  const update = useUpdateFinanceSettings();
  const form = useForm<TermsFormInput, unknown, TermsFormValues>({
    resolver: zodResolver(termsFormSchema),
    mode: "onTouched",
    defaultValues: {
      buyer: termText(settings.buyer_payment_business_days),
      producer: termText(settings.producer_payment_business_days),
      shortfall: termText(settings.shortfall_charge_term_business_days),
    },
  });

  const onSubmit = async (values: TermsFormValues) => {
    const body: UpdateSettingsBody = {};
    if (values.buyer !== settings.buyer_payment_business_days) body.buyer_payment_business_days = values.buyer;
    if (values.producer !== settings.producer_payment_business_days) {
      body.producer_payment_business_days = values.producer;
    }
    if (values.shortfall !== settings.shortfall_charge_term_business_days) {
      body.shortfall_charge_term_business_days = values.shortfall;
    }
    if (Object.keys(body).length > 0) {
      await update.mutateAsync(body);
    }
    notify.success(SETTINGS_SECTION_TEXTS.saved);
  };

  return (
    <section className="flex flex-col gap-3">
      <SectionHeading
        id={TERMS_SECTION_ID}
        title={SETTINGS_SECTION_TEXTS.termsTitle}
        sentence={SETTINGS_SECTION_TEXTS.termsSentence}
      />
      <Form form={form} onSubmit={onSubmit} apiErrors={TERMS_API_ERRORS} className="gap-4">
        <FormField
          control={form.control}
          name="buyer"
          label={termLabel(SETTINGS_SECTION_TEXTS.buyer)}
          optional
          description={`${SETTINGS_SECTION_TEXTS.buyerHelp} ${SETTINGS_SECTION_TEXTS.clearHelp}`}
          render={({ field, controlProps }) => (
            <InputGroup className="max-md:h-11 md:max-w-56">
              <NumberTextInput
                {...controlProps}
                ref={field.ref}
                name={field.name}
                value={field.value}
                sanitize={digitsOnly}
                onChange={field.onChange}
                onBlur={field.onBlur}
                inputMode="numeric"
                placeholder={SETTINGS_SECTION_TEXTS.notInformed}
                grouped
              />
              <InputGroupAddon align="inline-end">
                <InputGroupText aria-hidden="true">{SETTINGS_SECTION_TEXTS.businessDays}</InputGroupText>
              </InputGroupAddon>
            </InputGroup>
          )}
        />
        <FormField
          control={form.control}
          name="producer"
          label={termLabel(SETTINGS_SECTION_TEXTS.producer)}
          optional
          description={`${SETTINGS_SECTION_TEXTS.producerHelp} ${SETTINGS_SECTION_TEXTS.clearHelp}`}
          render={({ field, controlProps }) => (
            <InputGroup className="max-md:h-11 md:max-w-56">
              <NumberTextInput
                {...controlProps}
                ref={field.ref}
                name={field.name}
                value={field.value}
                sanitize={digitsOnly}
                onChange={field.onChange}
                onBlur={field.onBlur}
                inputMode="numeric"
                placeholder={SETTINGS_SECTION_TEXTS.notInformed}
                grouped
              />
              <InputGroupAddon align="inline-end">
                <InputGroupText aria-hidden="true">{SETTINGS_SECTION_TEXTS.businessDays}</InputGroupText>
              </InputGroupAddon>
            </InputGroup>
          )}
        />
        <FormField
          control={form.control}
          name="shortfall"
          label={termLabel(SETTINGS_SECTION_TEXTS.shortfall)}
          optional
          description={`${SETTINGS_SECTION_TEXTS.shortfallHelp} ${SETTINGS_SECTION_TEXTS.clearHelp}`}
          render={({ field, controlProps }) => (
            <InputGroup className="max-md:h-11 md:max-w-56">
              <NumberTextInput
                {...controlProps}
                ref={field.ref}
                name={field.name}
                value={field.value}
                sanitize={digitsOnly}
                onChange={field.onChange}
                onBlur={field.onBlur}
                inputMode="numeric"
                placeholder={SETTINGS_SECTION_TEXTS.notInformed}
                grouped
              />
              <InputGroupAddon align="inline-end">
                <InputGroupText aria-hidden="true">{SETTINGS_SECTION_TEXTS.businessDays}</InputGroupText>
              </InputGroupAddon>
            </InputGroup>
          )}
        />
        <p className="max-w-prose text-sm text-muted-foreground">{SETTINGS_SECTION_TEXTS.termsNote}</p>
        <div className="flex md:justify-end">
          <SubmitButton pendingLabel="Salvando…" className="max-md:h-11 max-md:w-full">
            Salvar{" "}<span className="sr-only">prazos</span>
          </SubmitButton>
        </div>
      </Form>
    </section>
  );
}

function daysText(days: number | null): string {
  return days === null ? SETTINGS_SECTION_TEXTS.notInformed : `${days} ${days === 1 || days === 0 ? "dia útil" : "dias úteis"}`;
}

export function ShareholdersReadOnly({ settings, grainMerchant }: { settings: FinanceSettings; grainMerchant: boolean }) {
  const canReadPartners = useCan("partner:read");
  const canReadCapacity = useCan("receiving_capacity:read");
  const namesHidden = !canReadPartners && !canReadCapacity;
  return (
    <section className="flex flex-col gap-2">
      <SectionHeading
        id={SHAREHOLDERS_SECTION_ID}
        title={SETTINGS_SECTION_TEXTS.shareholdersTitle}
        sentence={grainMerchant ? SETTINGS_SECTION_TEXTS.shareholdersSentence : SETTINGS_SECTION_TEXTS.farmShareholdersSentence}
      />
      {settings.shareholders.length === 0 ? (
        <p>{SETTINGS_SECTION_TEXTS.noShareholdersReadOnly}</p>
      ) : (
        <ul className="flex flex-col gap-1">
          {settings.shareholders.map((item) => (
            <li key={item.partner_id} className={item.partner_name === null ? "text-muted-foreground" : undefined}>
              {item.partner_name === null && namesHidden ? SETTINGS_SECTION_TEXTS.nameUnavailable : nameOf(item)}
            </li>
          ))}
        </ul>
      )}
      {grainMerchant ? (
        <>
          <Separator />
          <ShareholderFeeFreeReadOnly settings={settings} />
        </>
      ) : null}
    </section>
  );
}

export function TermsReadOnly({ settings }: { settings: FinanceSettings }) {
  return (
    <section className="flex flex-col gap-2">
      <SectionHeading
        id={TERMS_SECTION_ID}
        title={SETTINGS_SECTION_TEXTS.termsTitle}
        sentence={SETTINGS_SECTION_TEXTS.termsSentence}
      />
      <p>{`${SETTINGS_SECTION_TEXTS.buyer}: ${daysText(settings.buyer_payment_business_days)}`}</p>
      <p>{`${SETTINGS_SECTION_TEXTS.producer}: ${daysText(settings.producer_payment_business_days)}`}</p>
      <p>{`${SETTINGS_SECTION_TEXTS.shortfall}: ${daysText(settings.shortfall_charge_term_business_days)}`}</p>
      <p className="max-w-prose text-sm text-muted-foreground">{SETTINGS_SECTION_TEXTS.termsNote}</p>
    </section>
  );
}
