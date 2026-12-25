"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { CalendarClock, Hourglass, Info, TriangleAlert } from "lucide-react";
import Link from "next/link";
import { parseAsString, parseAsStringLiteral, useQueryStates } from "nuqs";
import { useEffect, useId, useRef, useState, type ReactNode } from "react";
import { Controller, useForm } from "react-hook-form";

import { CancelPurgeDialog } from "@/components/shared/cancel-purge-dialog";
import {
  CODE_MESSAGES,
  CODE_STEP_ALERTS,
  CodeField,
  ResendCode,
  resendAvailableAt,
} from "@/components/shared/code-confirmation";
import { DocumentTitle } from "@/components/shared/document-title";
import { ErrorAlert } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { Form } from "@/components/shared/form";
import { NotFoundState } from "@/components/shared/not-found-state";
import { PageBreadcrumb, type BreadcrumbStep } from "@/components/shared/page-breadcrumb";
import { PageHeader } from "@/components/shared/page-header";
import { StatusBadge } from "@/components/shared/status-badge";
import { SubmitButton } from "@/components/shared/submit-button";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { FieldLegend, FieldSet } from "@/components/ui/field";
import { RadioGroup } from "@/components/ui/radio-group";
import { Skeleton } from "@/components/ui/skeleton";
import { Spinner } from "@/components/ui/spinner";
import { useActiveCompany } from "@/lib/account/active-company-context";
import { accountKeys } from "@/lib/account/keys";
import {
  companyQueryOptions,
  useMe,
  type Company,
  type CompanyPurge,
  type Me,
} from "@/lib/account/queries";
import { errorMessage, isApiError } from "@/lib/api/api-error";
import { APP_NAME } from "@/lib/brand";
import { hideEmail, hidePhone } from "@/lib/fiscal-formats";
import { applyApiError, type ApiErrorOptions } from "@/lib/form-errors";
import { documentTypeLabel, formatDocument } from "@/lib/formatters";
import { notify } from "@/lib/notify";
import type { CompanyPurgeRequest, PurgeTarget } from "@/lib/records/company-purge";
import {
  COMPANY_EXPORTS_PATH,
  COMPANY_SETTINGS_PATH,
  REMOVED_COMPANIES_PATH,
} from "@/lib/routes";

import {
  readCompanyPurge,
  rereadCompanyPurge,
  useConfirmCompanyPurge,
  useRemovedCompany,
  useRequestCompanyPurge,
  type PurgeChannel,
} from "../api/company-purge";
import {
  PURGE_CHANNELS,
  purgeChannelSchema,
  purgeCodeSchema,
  type PurgeChannelValues,
  type PurgeCodeValues,
} from "../schemas/company-purge-schema";
import {
  CANCEL_REQUEST_LABEL,
  DELETE_DATA_LABEL,
  EXPORTING_LABEL,
  PURGE_SECTION_TITLE,
  REMOVED_COMPANIES_TITLE,
  purgeDateText,
  registeredToast,
  requestedByText,
} from "./company-purge-labels";
import { RadioChoice } from "./radio-choice";

export const POLL_INTERVAL_MS = 1_500;
export const POLL_TRIES = 10;
export const PURGE_ALREADY_SCHEDULED_CODE = "purge_already_scheduled";

const ANNOUNCE_DELAY_MS = 150;
const INVALID_CODE = "invalid_code";
const LINK_CLASSES = "h-auto min-h-11 self-start px-0 md:min-h-6";

const STEP_CONFIRM = "Você confirma o pedido com um código que enviamos para você.";
const STEP_ZIP = "Reunimos os dados num arquivo .zip e só então apagamos tudo.";
const STEP_DOWNLOAD =
  "Você baixa o arquivo aqui, com a sua conta, por 30 dias. Depois ele é apagado.";

export const PURGE_TEXTS = {
  howItWorks: "Como funciona",
  archive: "O que vai no arquivo",
  archiveContents: {
    grain_merchant:
      "Planilhas (CSV) da companhia, do estoque, da balança, do financeiro, do fiscal e da auditoria, e o XML e o PDF de cada nota fiscal. Vão também o e-mail e o celular dos membros.",
    farm: "Planilhas (CSV) da companhia, do estoque, do financeiro, do fiscal e da auditoria, e o XML e o PDF de cada nota fiscal. Vão também o e-mail e o celular dos membros.",
  },
  archiveParagraphs: [
    "Não vão: o certificado digital, as chaves de integração, as sessões e os códigos.",
    "Guarde os XMLs das notas por 5 anos: é uma obrigação legal da empresa.",
    "Só você poderá baixar o arquivo. Os outros donos são avisados.",
  ],
  channelLegend: "Onde você quer receber o código?",
  receiveCode: "Receber código",
  askingCode: "Pedindo código…",
  cancel: "Cancelar",
  confirmTitle: "Confirme o pedido",
  elsewhere: "Receber em outro lugar",
  back: "Voltar",
  confirm: "Confirmar pedido",
  confirming: "Confirmando…",
  stepTwo: "Passo 2 de 2: confirme o pedido",
  registering: "Código confirmado. Estamos registrando o pedido.",
  stalledTitle: "O pedido ainda não apareceu",
  stalledText:
    "Confirmamos o código, mas a companhia ainda não mostra a data. Pode ser só uma demora. Se não aparecer, peça de novo.",
  refresh: "Atualizar",
  restart: "Pedir de novo",
  scheduledTitle: "Pedido registrado",
  exportsLink: "Dados exportados",
} as const;

type PurgeTexts = {
  title: (name: string | null) => string;
  dynamicTitle: boolean;
  trail: readonly [BreadcrumbStep, ...BreadcrumbStep[]];
  current: string;
  backHref: string;
  backListName: string;
  warningTitle: string | null;
  warning: string;
  steps: readonly string[];
  scheduledNote: string;
};

export const ACTIVE_PURGE_TEXTS: PurgeTexts = {
  title: () => PURGE_SECTION_TITLE,
  dynamicTitle: false,
  trail: [{ label: "Dados da companhia", href: COMPANY_SETTINGS_PATH }],
  current: PURGE_SECTION_TITLE,
  backHref: COMPANY_SETTINGS_PATH,
  backListName: "a companhia",
  warningTitle: "Apagar é definitivo.",
  warning: `Depois do prazo, os dados saem do ${APP_NAME}. A única cópia fica no arquivo .zip que você vai baixar.`,
  steps: [
    STEP_CONFIRM,
    "Por 24 horas a companhia funciona como sempre. Todos os membros veem um aviso, e qualquer dono pode cancelar.",
    "Passadas as 24 horas, ninguém mais abre a companhia e as chaves de integração deixam de funcionar.",
    STEP_ZIP,
    STEP_DOWNLOAD,
  ],
  scheduledNote:
    "Até lá, a companhia funciona como sempre, e o que for registrado também vai no arquivo. Qualquer dono pode cancelar o pedido. Depois do prazo, o pedido não pode mais ser cancelado.",
};

export const REMOVED_PURGE_TEXTS: PurgeTexts = {
  title: (name) => (name ? `${DELETE_DATA_LABEL} de ${name}` : DELETE_DATA_LABEL),
  dynamicTitle: true,
  trail: [{ label: REMOVED_COMPANIES_TITLE, href: REMOVED_COMPANIES_PATH }],
  current: DELETE_DATA_LABEL,
  backHref: REMOVED_COMPANIES_PATH,
  backListName: "companhias removidas",
  warningTitle: null,
  warning:
    "Esta companhia já foi removida e ninguém a abre mais. Apagar os dados é definitivo: a única cópia fica no arquivo .zip que você vai baixar.",
  steps: [
    STEP_CONFIRM,
    "Passadas as 24 horas, reunimos os dados. Como a companhia já está fora de uso, não há aviso para os membros; qualquer dono pode cancelar em Companhias removidas.",
    STEP_ZIP,
    STEP_DOWNLOAD,
  ],
  scheduledNote:
    "Até lá, nada muda: a companhia continua removida, com os dados guardados. Qualquer dono pode cancelar o pedido. Depois do prazo, o pedido não pode mais ser cancelado.",
};

const purgeParams = {
  pedido: parseAsString,
  canal: parseAsStringLiteral(PURGE_CHANNELS),
};

const REQUEST_ERRORS: ApiErrorOptions<PurgeChannelValues> = { codes: { invalid: "alert", ...CODE_STEP_ALERTS } };
const CONFIRM_ERRORS: ApiErrorOptions<PurgeCodeValues> = {
  codes: { [INVALID_CODE]: "code", ...CODE_STEP_ALERTS },
};
const RESEND_ERRORS: ApiErrorOptions<PurgeCodeValues> = { fallback: "alert" };

type ChooseFocus = "load" | "return" | "none";
type Registration = "idle" | "registering" | "stalled";

function wait(milliseconds: number): Promise<void> {
  return new Promise((resolve) => window.setTimeout(resolve, milliseconds));
}

export function sentToText(channel: PurgeChannel, me: Me): string {
  const tail =
    "O código vale por 10 minutos. Depois de confirmado, você e os outros donos têm 24 horas para cancelar.";
  return channel === "whatsapp" || me.email === null
    ? `Enviamos um código de 6 dígitos por WhatsApp para ${hidePhone(me.phone)}. ${tail}`
    : `Enviamos um código de 6 dígitos para ${hideEmail(me.email)}. ${tail}`;
}

type ForcedChannel = { channel: PurgeChannel; line: string };

export function forcedPurgeChannel(me: Me): ForcedChannel | null {
  if (me.email === null) {
    return {
      channel: "whatsapp",
      line: `O código vai por WhatsApp para ${hidePhone(me.phone)}. Você não tem e-mail cadastrado.`,
    };
  }
  if (!me.email_proven) {
    return {
      channel: "whatsapp",
      line: `O código vai por WhatsApp para ${hidePhone(me.phone)}. Seu e-mail ainda não foi confirmado.`,
    };
  }
  if (!me.phone_proven) {
    return {
      channel: "email",
      line: `O código vai por e-mail para ${hideEmail(me.email)}. Seu celular ainda não foi confirmado.`,
    };
  }
  return null;
}

function hasPhone(me: Me): boolean {
  return me.phone.trim() !== "";
}

function companyLine(company: Company): string {
  return `${company.name} · ${documentTypeLabel(company.document)} ${formatDocument(company.document)}`;
}

function useRegistrationWatch(target: PurgeTarget, onRegistered: (purgeAt: string) => void) {
  const queryClient = useQueryClient();
  const [state, setState] = useState<Registration>("idle");
  const [checking, setChecking] = useState(false);
  const alive = useRef(true);
  const run = useRef(0);

  useEffect(() => {
    alive.current = true;
    return () => {
      alive.current = false;
    };
  }, []);

  const check = async (id: number): Promise<boolean> => {
    let purge: CompanyPurge | null;
    try {
      purge = await readCompanyPurge(queryClient, target);
    } catch {
      return false;
    }
    if (!purge || !alive.current || run.current !== id) return false;
    run.current += 1;
    setState("idle");
    onRegistered(purge.purge_at);
    return true;
  };

  const start = () => {
    run.current += 1;
    const id = run.current;
    setState("registering");
    void (async () => {
      for (let attempt = 0; attempt < POLL_TRIES; attempt += 1) {
        await wait(POLL_INTERVAL_MS);
        if (!alive.current || run.current !== id) return;
        if (await check(id)) return;
      }
      if (alive.current && run.current === id) setState("stalled");
    })();
  };

  const retry = async () => {
    setChecking(true);
    await check(run.current);
    if (alive.current) setChecking(false);
  };

  const reset = () => {
    run.current += 1;
    setState("idle");
  };

  return { state, checking, start, retry, reset };
}

function PurgeFrame({
  texts,
  company,
  children,
}: {
  texts: PurgeTexts;
  company: Company | null;
  children: ReactNode;
}) {
  const title = texts.title(company?.name ?? null);
  return (
    <div className="mx-auto w-full max-w-2xl">
      {texts.dynamicTitle && company ? <DocumentTitle title={title} /> : null}
      <PageHeader
        title={title}
        description={company ? companyLine(company) : undefined}
        breadcrumb={<PageBreadcrumb trail={texts.trail} current={texts.current} />}
      />
      {children}
    </div>
  );
}

function PurgeSkeleton() {
  return (
    <div role="status" aria-busy="true" className="flex flex-col gap-8">
      <span className="sr-only">Carregando…</span>
      <Skeleton className="h-20" />
      <div className="flex flex-col gap-3">
        <Skeleton className="h-6 w-40" />
        {[0, 1, 2, 3, 4].map((line) => (
          <Skeleton key={line} className="h-5" />
        ))}
      </div>
      <div className="grid gap-2 sm:grid-cols-2">
        <Skeleton className="h-14" />
        <Skeleton className="h-14" />
      </div>
    </div>
  );
}

function StepActions({
  backHref,
  backLabel,
  submitLabel,
  pendingLabel,
  destructive = false,
}: {
  backHref: string;
  backLabel: string;
  submitLabel: string;
  pendingLabel: string;
  destructive?: boolean;
}) {
  return (
    <div className="flex flex-col-reverse gap-2 sm:flex-row sm:justify-end">
      <Button asChild variant="outline" className="max-sm:h-11">
        <Link href={backHref}>{backLabel}</Link>
      </Button>
      <SubmitButton
        variant={destructive ? "destructive" : "default"}
        pendingLabel={pendingLabel}
        className="max-sm:h-11"
      >
        {submitLabel}
      </SubmitButton>
    </div>
  );
}

function Explanation({ texts, kind }: { texts: PurgeTexts; kind: Company["kind"] }) {
  const howId = useId();
  const archiveId = useId();
  return (
    <>
      <Alert variant="warning" role="note">
        <TriangleAlert aria-hidden="true" />
        {texts.warningTitle ? <AlertTitle>{texts.warningTitle}</AlertTitle> : null}
        <AlertDescription>{texts.warning}</AlertDescription>
      </Alert>
      <section aria-labelledby={howId} className="flex flex-col gap-3">
        <h2 id={howId} className="text-lg font-semibold">
          {PURGE_TEXTS.howItWorks}
        </h2>
        <ol className="flex list-decimal flex-col gap-2 pl-5 text-base">
          {texts.steps.map((step) => (
            <li key={step}>{step}</li>
          ))}
        </ol>
      </section>
      <section aria-labelledby={archiveId} className="flex flex-col gap-3">
        <h2 id={archiveId} className="text-lg font-semibold">
          {PURGE_TEXTS.archive}
        </h2>
        {[PURGE_TEXTS.archiveContents[kind], ...PURGE_TEXTS.archiveParagraphs].map((paragraph) => (
          <p key={paragraph} className="max-w-prose">
            {paragraph}
          </p>
        ))}
      </section>
    </>
  );
}

function ChooseStep({
  target,
  texts,
  kind,
  me,
  channel,
  focus,
  onRequested,
  onRequestRefused,
}: {
  target: PurgeTarget;
  texts: PurgeTexts;
  kind: Company["kind"];
  me: Me;
  channel: PurgeChannel;
  focus: ChooseFocus;
  onRequested: (request: CompanyPurgeRequest, channel: PurgeChannel) => void;
  onRequestRefused: (error: unknown) => boolean;
}) {
  const queryClient = useQueryClient();
  const email = me.email;
  const forced = forcedPurgeChannel(me);
  const request = useRequestCompanyPurge(target);
  const choices = useRef<HTMLDivElement>(null);
  const form = useForm<PurgeChannelValues>({
    resolver: zodResolver(purgeChannelSchema),
    defaultValues: { channel },
  });

  useEffect(() => {
    if (focus === "none") return;
    const checked = choices.current?.querySelector<HTMLElement>(
      '[role="radio"][data-state="checked"]',
    );
    checked?.focus({ preventScroll: focus === "load" });
  }, [focus]);

  const onSubmit = async (values: PurgeChannelValues) => {
    const chosen: PurgeChannel = forced?.channel ?? values.channel;
    let created: CompanyPurgeRequest;
    try {
      created = await request.mutateAsync(chosen);
    } catch (error) {
      if (onRequestRefused(error)) return;
      if (isApiError(error) && error.field === "channel") void queryClient.invalidateQueries({ queryKey: accountKeys.me() });
      throw error;
    }
    onRequested(created, chosen);
  };

  return (
    <div className="flex flex-col gap-8">
      <Explanation texts={texts} kind={kind} />
      <Form
        form={form}
        onSubmit={onSubmit}
        apiErrors={REQUEST_ERRORS}
        warnOnLeave={false}
        className="gap-6"
      >
        {forced !== null || email === null ? (
          <p>{forced?.line}</p>
        ) : (
        <Controller
          control={form.control}
          name="channel"
          render={({ field }) => (
            <FieldSet className="gap-0">
              <FieldLegend variant="label">{PURGE_TEXTS.channelLegend}</FieldLegend>
              <RadioGroup
                ref={choices}
                name={field.name}
                value={field.value}
                onValueChange={field.onChange}
                className="grid gap-2 sm:grid-cols-2"
              >
                {hasPhone(me) ? (
                  <RadioChoice value="whatsapp" label="WhatsApp" description={hidePhone(me.phone)} />
                ) : null}
                <RadioChoice value="email" label="E-mail" description={hideEmail(email)} />
              </RadioGroup>
            </FieldSet>
          )}
        />
        )}
        <StepActions
          backHref={texts.backHref}
          backLabel={PURGE_TEXTS.cancel}
          submitLabel={PURGE_TEXTS.receiveCode}
          pendingLabel={PURGE_TEXTS.askingCode}
        />
      </Form>
    </div>
  );
}

function CodeStep({
  target,
  texts,
  me,
  channel,
  requestId,
  requestedAt: initialRequestedAt,
  onNewRequest,
  onConfirmed,
  onElsewhere,
  onRequestRefused,
}: {
  target: PurgeTarget;
  texts: PurgeTexts;
  me: Me;
  channel: PurgeChannel;
  requestId: string;
  requestedAt: number | null;
  onNewRequest: (requestId: string) => void;
  onConfirmed: () => void;
  onElsewhere: () => void;
  onRequestRefused: (error: unknown) => boolean;
}) {
  const formId = useId();
  const headingId = useId();
  const confirm = useConfirmCompanyPurge();
  const request = useRequestCompanyPurge(target);
  const [requestedAt, setRequestedAt] = useState(initialRequestedAt);
  const [resent, setResent] = useState(false);
  const [wrongAttempts, setWrongAttempts] = useState(0);
  const form = useForm<PurgeCodeValues>({
    resolver: zodResolver(purgeCodeSchema),
    mode: "onSubmit",
    reValidateMode: "onSubmit",
    defaultValues: { code: "" },
  });

  const submit = () => {
    const element = document.getElementById(formId);
    if (element instanceof HTMLFormElement) element.requestSubmit();
  };

  const onSubmit = async (values: PurgeCodeValues) => {
    try {
      await confirm.mutateAsync({ purge_request_id: requestId, code: values.code });
    } catch (error) {
      if (isApiError(error) && error.code === INVALID_CODE) {
        setWrongAttempts((count) => count + 1);
        form.setValue("code", "");
      }
      throw error;
    }
    onConfirmed();
  };

  const resend = async () => {
    form.clearErrors("root.api");
    let created: CompanyPurgeRequest;
    try {
      created = await request.mutateAsync(channel);
    } catch (error) {
      if (!onRequestRefused(error)) applyApiError(form, error, RESEND_ERRORS);
      return;
    }
    onNewRequest(created.id);
    setRequestedAt(Date.now());
    setResent(true);
    setWrongAttempts(0);
    form.clearErrors("code");
    form.setValue("code", "");
    notify.success(CODE_MESSAGES.resent);
  };

  return (
    <section aria-labelledby={headingId} className="flex flex-col gap-4">
      <h2 id={headingId} className="text-lg font-semibold">
        {PURGE_TEXTS.confirmTitle}
      </h2>
      <p className="max-w-prose text-muted-foreground">{sentToText(channel, me)}</p>
      <Form
        id={formId}
        form={form}
        onSubmit={onSubmit}
        apiErrors={CONFIRM_ERRORS}
        warnOnLeave={false}
        className="gap-6"
      >
        <CodeField
          control={form.control}
          name="code"
          verb="confirmamos"
          onComplete={submit}
          wrongAttempts={wrongAttempts}
          resent={resent}
        />
        <div className="flex flex-col items-start gap-1">
          <ResendCode
            availableAt={requestedAt === null ? null : resendAvailableAt(requestedAt)}
            onResend={() => void resend()}
            pending={request.isPending}
          />
          {forcedPurgeChannel(me) !== null ? null : (
            <Button type="button" variant="link" className={LINK_CLASSES} onClick={onElsewhere}>
              {PURGE_TEXTS.elsewhere}
            </Button>
          )}
        </div>
        <StepActions
          backHref={texts.backHref}
          backLabel={PURGE_TEXTS.back}
          submitLabel={PURGE_TEXTS.confirm}
          pendingLabel={PURGE_TEXTS.confirming}
          destructive
        />
      </Form>
    </section>
  );
}

function RegistrationNotice({
  state,
  checking,
  onRetry,
  onRestart,
}: {
  state: Exclude<Registration, "idle">;
  checking: boolean;
  onRetry: () => void;
  onRestart: () => void;
}) {
  if (state === "registering") {
    return (
      <Alert variant="info" role="status">
        <Spinner aria-hidden="true" role={undefined} aria-label={undefined} />
        <AlertDescription>{PURGE_TEXTS.registering}</AlertDescription>
      </Alert>
    );
  }
  return (
    <Alert variant="warning" role="status">
      <TriangleAlert aria-hidden="true" />
      <AlertTitle>{PURGE_TEXTS.stalledTitle}</AlertTitle>
      <AlertDescription className="flex flex-col items-start gap-3">
        <p>{PURGE_TEXTS.stalledText}</p>
        <span className="flex flex-wrap gap-2">
          <Button
            type="button"
            variant="outline"
            disabled={checking}
            className="text-foreground max-sm:h-11"
            onClick={onRetry}
          >
            {PURGE_TEXTS.refresh}
          </Button>
          <Button
            type="button"
            variant="outline"
            className="text-foreground max-sm:h-11"
            onClick={onRestart}
          >
            {PURGE_TEXTS.restart}
          </Button>
        </span>
      </AlertDescription>
    </Alert>
  );
}

function ScheduledView({
  purge,
  note,
  notice,
  focusHeading,
  onCancel,
}: {
  purge: CompanyPurge;
  note: string;
  notice: string | null;
  focusHeading: boolean;
  onCancel: () => void;
}) {
  const heading = useRef<HTMLHeadingElement>(null);
  const exporting = purge.status === "exporting";

  useEffect(() => {
    if (focusHeading) heading.current?.focus();
  }, [focusHeading]);

  return (
    <div className="flex flex-col gap-6">
      {notice ? (
        <Alert variant="info" role="status">
          <Info aria-hidden="true" />
          <AlertDescription>{notice}</AlertDescription>
        </Alert>
      ) : null}
      <Alert variant="warning" role="note">
        <CalendarClock aria-hidden="true" />
        <AlertTitle>
          <h2 ref={heading} tabIndex={-1} className="text-base font-semibold">
            {PURGE_TEXTS.scheduledTitle}
          </h2>
        </AlertTitle>
        <AlertDescription className="flex flex-col items-start gap-1">
          <p>{purgeDateText(purge.purge_at)}</p>
          {purge.requested_by_name ? <p>{requestedByText(purge.requested_by_name)}</p> : null}
          {exporting ? (
            <p className="mt-2 flex flex-wrap items-center gap-x-3 gap-y-2">
              <StatusBadge variant="info" icon={Hourglass} label={EXPORTING_LABEL} />
              <Link href={COMPANY_EXPORTS_PATH}>{PURGE_TEXTS.exportsLink}</Link>
            </p>
          ) : null}
        </AlertDescription>
      </Alert>
      {exporting ? null : (
        <>
          <p className="max-w-prose">{note}</p>
          <div className="flex sm:justify-end">
            <Button
              type="button"
              variant="outline"
              className="max-sm:h-11 max-sm:w-full"
              onClick={onCancel}
            >
              {CANCEL_REQUEST_LABEL}
            </Button>
          </div>
        </>
      )}
    </div>
  );
}

function PurgeFlow({
  target,
  company,
  texts,
  me,
}: {
  target: PurgeTarget;
  company: Company;
  texts: PurgeTexts;
  me: Me;
}) {
  const queryClient = useQueryClient();
  const [{ pedido, canal }, setParams] = useQueryStates(purgeParams);
  const [requestedAt, setRequestedAt] = useState<number | null>(null);
  const [chooseFocus, setChooseFocus] = useState<ChooseFocus>("load");
  const [notice, setNotice] = useState<string | null>(null);
  const [notFound, setNotFound] = useState(false);
  const [focusScheduled, setFocusScheduled] = useState(false);
  const [canceling, setCanceling] = useState(false);
  const [announcement, setAnnouncement] = useState("");
  const announcing = useRef<number | undefined>(undefined);
  useEffect(() => () => window.clearTimeout(announcing.current), []);
  const registration = useRegistrationWatch(target, (purgeAt) => {
    notify.success(registeredToast(purgeAt));
    setFocusScheduled(true);
  });

  const channel: PurgeChannel =
    forcedPurgeChannel(me)?.channel ??
    (me.email !== null && (!hasPhone(me) || canal === "email") ? "email" : "whatsapp");
  const purge = company.purge;

  const onRequestRefused = (error: unknown): boolean => {
    if (!isApiError(error)) return false;
    if (error.code === PURGE_ALREADY_SCHEDULED_CODE) {
      setNotice(error.message);
      void setParams({ pedido: null });
      void rereadCompanyPurge(queryClient, target);
      return true;
    }
    if (error.status === 404) {
      setNotFound(true);
      return true;
    }
    return false;
  };

  const onRequested = (request: CompanyPurgeRequest, chosen: PurgeChannel) => {
    setRequestedAt(Date.now());
    setAnnouncement("");
    void setParams({ pedido: request.id, canal: chosen });
    announcing.current = window.setTimeout(() => setAnnouncement(PURGE_TEXTS.stepTwo), ANNOUNCE_DELAY_MS);
  };

  const backToChoice = () => {
    window.clearTimeout(announcing.current);
    setChooseFocus("return");
    setAnnouncement("");
    void setParams({ pedido: null });
  };

  if (notFound) {
    return <NotFoundState listName={texts.backListName} listHref={texts.backHref} />;
  }

  let content: ReactNode;
  if (purge) {
    content = (
      <ScheduledView
        purge={purge}
        note={texts.scheduledNote}
        notice={notice}
        focusHeading={focusScheduled}
        onCancel={() => setCanceling(true)}
      />
    );
  } else if (registration.state !== "idle") {
    content = (
      <RegistrationNotice
        state={registration.state}
        checking={registration.checking}
        onRetry={() => void registration.retry()}
        onRestart={() => {
          registration.reset();
          setChooseFocus("return");
        }}
      />
    );
  } else if (pedido) {
    content = (
      <CodeStep
        target={target}
        texts={texts}
        me={me}
        channel={channel}
        requestId={pedido}
        requestedAt={requestedAt}
        onNewRequest={(id) => void setParams({ pedido: id })}
        onConfirmed={() => {
          setAnnouncement("");
          void setParams({ pedido: null });
          registration.start();
        }}
        onElsewhere={backToChoice}
        onRequestRefused={onRequestRefused}
      />
    );
  } else {
    content = (
      <ChooseStep
        target={target}
        texts={texts}
        kind={company.kind}
        me={me}
        channel={channel}
        focus={chooseFocus}
        onRequested={onRequested}
        onRequestRefused={onRequestRefused}
      />
    );
  }

  return (
    <PurgeFrame texts={texts} company={company}>
      {content}
      <p aria-live="polite" className="sr-only">
        {announcement}
      </p>
      <CancelPurgeDialog
        open={canceling}
        onOpenChange={setCanceling}
        target={target}
        companyName={company.name}
        onCanceled={() => {
          setNotice(null);
          setFocusScheduled(false);
          setChooseFocus("none");
          registration.reset();
          void setParams({ pedido: null });
        }}
      />
    </PurgeFrame>
  );
}

export function ActiveCompanyPurgePage() {
  const active = useActiveCompany();
  const me = useMe();
  const companyId = active?.company.id ?? "";
  const query = useQuery({ ...companyQueryOptions(companyId), enabled: active !== null });

  if (active && active.membership.role !== "owner") return <ForbiddenState />;
  if (isApiError(query.error) && query.error.status === 403) return <ForbiddenState />;
  if (isApiError(query.error) && query.error.status === 404) {
    return (
      <NotFoundState
        listName={ACTIVE_PURGE_TEXTS.backListName}
        listHref={ACTIVE_PURGE_TEXTS.backHref}
      />
    );
  }

  if (!active || query.isPending || !me.data) {
    return (
      <PurgeFrame texts={ACTIVE_PURGE_TEXTS} company={null}>
        <PurgeSkeleton />
      </PurgeFrame>
    );
  }
  if (!query.data) {
    return (
      <PurgeFrame texts={ACTIVE_PURGE_TEXTS} company={null}>
        <ErrorAlert message={errorMessage(query.error)} onRetry={() => void query.refetch()} />
      </PurgeFrame>
    );
  }
  return (
    <PurgeFlow
      target={{ kind: "active", companyId: query.data.id }}
      company={query.data}
      texts={ACTIVE_PURGE_TEXTS}
      me={me.data}
    />
  );
}

export function RemovedCompanyPurgePage({ id }: { id: string }) {
  const me = useMe();
  const removed = useRemovedCompany(id);
  const company = removed.data ?? null;

  if (removed.isPending) {
    return (
      <PurgeFrame texts={REMOVED_PURGE_TEXTS} company={null}>
        <PurgeSkeleton />
      </PurgeFrame>
    );
  }
  if (removed.data === undefined) {
    return (
      <PurgeFrame texts={REMOVED_PURGE_TEXTS} company={null}>
        <ErrorAlert message={errorMessage(removed.error)} onRetry={() => void removed.refetch()} />
      </PurgeFrame>
    );
  }
  if (!company) {
    return (
      <NotFoundState
        listName={REMOVED_PURGE_TEXTS.backListName}
        listHref={REMOVED_PURGE_TEXTS.backHref}
      />
    );
  }
  if (!me.data) {
    return (
      <PurgeFrame texts={REMOVED_PURGE_TEXTS} company={company}>
        <PurgeSkeleton />
      </PurgeFrame>
    );
  }
  return (
    <PurgeFlow
      target={{ kind: "removed", companyId: company.id }}
      company={company}
      texts={REMOVED_PURGE_TEXTS}
      me={me.data}
    />
  );
}
