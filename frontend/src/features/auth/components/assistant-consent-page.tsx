"use client";

import { CircleAlert, Info, TriangleAlert } from "lucide-react";
import Link from "next/link";
import { useSearchParams } from "next/navigation";
import { useEffect, useId, useRef, useState, type ReactNode, type Ref } from "react";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { ErrorAlert } from "@/components/shared/error-state";
import { PendingButton } from "@/components/shared/pending-button";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Label } from "@/components/ui/label";
import { RadioGroup, RadioGroupItem } from "@/components/ui/radio-group";
import { Skeleton } from "@/components/ui/skeleton";
import { removeCurrentSession, useEndSession } from "@/lib/account/end-session";
import { useMe } from "@/lib/account/queries";
import { errorMessage, isApiError, isHandledByTheShell } from "@/lib/api/api-error";
import { APP_NAME } from "@/lib/brand";
import { notify } from "@/lib/notify";
import { signInHref } from "@/lib/return-path";
import { CREATE_COMPANY_PATH } from "@/lib/routes";
import { useOnlineStatus } from "@/lib/use-online-status";

import {
  READ_SCOPE,
  useAssistantAuthorization,
  useConsentAssistant,
  useDenyAssistant,
  type AssistantAuthorization,
  type AssistantAuthorizationCompany,
} from "../api/assistant";

import {
  ASSISTANT_SCOPES,
  FULL_ACCESS_OUT_OF_SCOPE,
  FULL_ACCESS_TITLE,
  FULL_SCOPE,
  ALLOW_FULL_LABEL,
  ALLOW_LABEL,
  MULTI_COMPANY_NOTICE,
  READ_ONLY_REQUEST_NOTE,
  REPLACES_TEXT,
  REPLACES_TICKED_TEXT,
  fullAccessPoints,
  joinNames,
  notEnabledLine,
} from "./assistant-scopes";
import { OwnerBadge, ScopeChoice } from "./assistant-consent-scope";

export const INVALID_REQUEST_PARAM = "invalid";
export const INVALID_TITLE = "Este pedido não vale mais";
export const INVALID_TEXT = "Volte ao Claude e toque em Conectar de novo.";
export const COMPANY_QUESTION = "Em qual companhia o assistente vai trabalhar?";
export const COMPANIES_QUESTION = "Em quais companhias o assistente vai trabalhar?";
export const COMPANIES_HINT = "Marque uma ou mais.";
export const CHOOSE_COMPANY_ERROR = "Escolha a companhia.";
export const CHOOSE_COMPANIES_ERROR = "Escolha ao menos uma companhia.";
export const ONE_COMPANY_ONLY_TEXT = "Escolha uma companhia só.";
export const READ_ONLY_REQUEST_TEXT = READ_ONLY_REQUEST_NOTE;

export function disabledNowText(names: readonly string[]): string {
  return `O assistente foi desativado em ${joinNames(names)}. Confira a escolha e permita de novo.`;
}
export const DATA_NOTICE =
  "O que o assistente lê é enviado ao provedor de IA que você usa com o Claude, incluindo dados pessoais de parceiros. Funcionários e ponto nunca são compartilhados. Peça só o que precisa.";
export const REDIRECT_DELAY_MS = 3_000;

export const browser = {
  leaveTo: (url: string) => window.location.assign(url),
};

const GONE_CODES = ["not_found", "assistant_authorization_gone", "conflict", "bad_request"];
const OUT_OF_SCOPE = [
  "Funcionários e ponto",
  "Chaves de integração, arquivos, contas de pagamento e sessões",
  "Auditoria",
  "Ações só do dono",
];
const READ_ONLY_OUT_OF_SCOPE = "Cadastrar, alterar, remover ou dar baixa";

export function consentTitle(clientName: string): string {
  return `Conectar o ${clientName} ao ${APP_NAME}`;
}

function isGone(error: unknown): boolean {
  return isApiError(error) && GONE_CODES.includes(error.code);
}

function ConsentCard({ children }: { children: ReactNode }) {
  return (
    <div className="mx-auto flex w-full max-w-md flex-col gap-6 sm:rounded-xl sm:border sm:p-6">
      {children}
    </div>
  );
}

function Heading({ children }: { children: ReactNode }) {
  const heading = useRef<HTMLHeadingElement>(null);
  useEffect(() => heading.current?.focus(), []);
  return (
    <h1 ref={heading} tabIndex={-1} className="text-xl font-semibold outline-none">
      {children}
    </h1>
  );
}

function ConsentSkeleton() {
  return (
    <ConsentCard>
      <div role="status" aria-busy="true" className="flex flex-col gap-4">
        <span className="sr-only">Carregando…</span>
        <Skeleton className="h-7 w-3/4" />
        <Skeleton className="h-11" />
        <Skeleton className="h-11" />
        <Skeleton className="h-11" />
        <div className="flex gap-3">
          <Skeleton className="h-10 flex-1" />
          <Skeleton className="h-10 flex-1" />
        </div>
      </div>
    </ConsentCard>
  );
}

function InvalidRequest() {
  return (
    <ConsentCard>
      <Heading>Conectar o assistente</Heading>
      <Alert variant="destructive" role="alert">
        <CircleAlert aria-hidden="true" />
        <AlertTitle>{INVALID_TITLE}</AlertTitle>
        <AlertDescription>{INVALID_TEXT}</AlertDescription>
      </Alert>
    </ConsentCard>
  );
}

function SignedInAs({ name }: { name: string }) {
  const endSession = useEndSession();
  const [confirming, setConfirming] = useState(false);
  return (
    <p className="text-sm text-muted-foreground">
      Entrou como {name} ·{" "}
      <Button
        type="button"
        variant="link"
        className="h-auto p-0 align-baseline max-md:min-h-11"
        onClick={() => setConfirming(true)}
      >
        Não é você?
      </Button>
      <ConfirmDialog
        open={confirming}
        onOpenChange={setConfirming}
        title="Entrar com outra conta?"
        description="Você sai desta conta neste aparelho e volta para este pedido depois de entrar."
        confirmLabel="Entrar com outra conta"
        pendingLabel="Saindo…"
        variant="default"
        onConfirm={async () => {
          const back = `${window.location.pathname}${window.location.search}`;
          try {
            await removeCurrentSession();
          } catch (error) {
            if (!isApiError(error) || (error.status !== 401 && error.status !== 404)) throw error;
          }
          endSession(signInHref(back));
        }}
      />
    </p>
  );
}

function NoCompanyEnabled({
  title,
  text,
  action,
  denying,
  onCancel,
}: {
  title: string;
  text: string;
  action?: ReactNode;
  denying: boolean;
  onCancel: () => void;
}) {
  return (
    <>
      <Alert variant="info" role="status">
        <Info aria-hidden="true" />
        <AlertTitle>{title}</AlertTitle>
        <AlertDescription className="flex flex-col items-start gap-2">
          <p>{text}</p>
          {action}
        </AlertDescription>
      </Alert>
      <PendingButton
        type="button"
        variant="outline"
        pending={denying}
        pendingLabel="Cancelando…"
        className="max-sm:h-11 max-sm:w-full sm:self-end"
        onClick={onCancel}
      >
        Cancelar
      </PendingButton>
    </>
  );
}

function Consent({
  requestId,
  authorization,
  onGone,
  onRefresh,
}: {
  requestId: string;
  authorization: AssistantAuthorization;
  onGone: () => void;
  onRefresh: () => Promise<{ data?: AssistantAuthorization }>;
}) {
  const me = useMe();
  const online = useOnlineStatus();
  const consent = useConsentAssistant(requestId);
  const deny = useDenyAssistant(requestId);
  const groupLabelId = useId();
  const errorId = useId();
  const fullConsentId = `${groupLabelId}-full-consent`;
  const groupRef = useRef<HTMLDivElement>(null);
  const { client, companies } = authorization;
  const eligible = companies.filter((company) => company.assistant_enabled);
  const notEnabled = companies.filter((company) => !company.assistant_enabled);
  const asked = authorization.scopes.length > 0 ? authorization.scopes : [READ_SCOPE];
  const offered = ASSISTANT_SCOPES.filter((option) => asked.includes(option.value));
  const defaultScope: string = offered[0]?.value ?? READ_SCOPE;
  const many = eligible.length > 1;
  const multi = many && authorization.multi_company;
  const replaces = authorization.replaces_connection;
  const [choices, setChoices] = useState<Record<string, string>>(() => {
    if (eligible.length === 1 && eligible[0]) return { [eligible[0].id]: defaultScope };
    if (multi) {
      if (defaultScope === FULL_SCOPE) return {};
      const initial: Record<string, string> = {};
      for (const old of replaces?.companies ?? []) {
        if (!eligible.some((company) => company.id === old.company_id)) continue;
        initial[old.company_id] = defaultScope;
      }
      return initial;
    }
    const first = eligible[0];
    return first && (defaultScope !== FULL_SCOPE || eligible.length === 1) ? { [first.id]: defaultScope } : {};
  });
  const [preTicked] = useState(() => (replaces?.companies ?? []).some((old) => old.company_id in choices));
  const [choiceError, setChoiceError] = useState(false);
  const [failure, setFailure] = useState<string | null>(null);
  const [leavingTo, setLeavingTo] = useState<string | null>(null);
  const [slow, setSlow] = useState(false);
  const busy = consent.isPending || deny.isPending || leavingTo !== null;
  const isTicked = (company: AssistantAuthorizationCompany): boolean =>
    company.id in choices && offered.some((option) => option.value === choices[company.id]);
  const ticked = eligible.filter(isTicked);
  const selected = many && !multi ? ticked.slice(0, 1) : ticked;
  const scopeOf = (company: AssistantAuthorizationCompany): string => choices[company.id] ?? defaultScope;
  const fullCompanies = selected.filter((company) => scopeOf(company) === FULL_SCOPE);
  const readCompanies = selected.filter((company) => scopeOf(company) !== FULL_SCOPE);
  const fullAccess = fullCompanies.length > 0;
  const readOnlyRequest = !offered.some((option) => option.value === FULL_SCOPE);

  useEffect(() => {
    if (!leavingTo) return;
    browser.leaveTo(leavingTo);
    const timer = window.setTimeout(() => setSlow(true), REDIRECT_DELAY_MS);
    return () => window.clearTimeout(timer);
  }, [leavingTo]);

  const handleFailure = (error: unknown) => {
    if (isGone(error)) return onGone();
    if (isHandledByTheShell(error)) return;
    if (isApiError(error) && error.status === 429) {
      notify.error(error.message);
      return;
    }
    setFailure(errorMessage(error));
  };

  const tick = (company: AssistantAuthorizationCompany, ticked: boolean) => {
    setChoiceError(false);
    setChoices((current) => {
      const next = { ...current };
      if (ticked) next[company.id] = defaultScope;
      else delete next[company.id];
      return next;
    });
  };

  const setScope = (company: AssistantAuthorizationCompany, scope: string) =>
    setChoices((current) => ({ ...current, [company.id]: scope }));

  const handleAllow = async () => {
    if (busy) return;
    setFailure(null);
    if (selected.length === 0) {
      setChoiceError(true);
      groupRef.current
        ?.querySelector<HTMLButtonElement>('[role="checkbox"]:not(:disabled), [role="radio"]:not(:disabled)')
        ?.focus();
      return;
    }
    try {
      setLeavingTo(
        await consent.mutateAsync({
          companies: selected.map((company) => ({ company_id: company.id, scope: scopeOf(company) })),
        }),
      );
    } catch (error) {
      if (isApiError(error) && error.code === "assistant_disabled") {
        const fresh = (await onRefresh()).data;
        const gone = selected.filter(
          (company) => !fresh?.companies.some((item) => item.id === company.id && item.assistant_enabled),
        );
        setFailure(gone.length > 0 ? disabledNowText(gone.map((company) => company.name)) : error.message);
        return;
      }
      if (isApiError(error) && error.status === 422 && error.code === "invalid") {
        await onRefresh();
        setFailure(ONE_COMPANY_ONLY_TEXT);
        return;
      }
      if (isApiError(error) && error.status === 403) {
        setFailure(error.message);
        await onRefresh();
        return;
      }
      handleFailure(error);
    }
  };

  const handleCancel = async () => {
    if (busy) return;
    setFailure(null);
    try {
      setLeavingTo(await deny.mutateAsync());
    } catch (error) {
      handleFailure(error);
    }
  };

  if (leavingTo) {
    return (
      <ConsentCard>
        <Heading>{consentTitle(client.name)}</Heading>
        <p role="status" className="text-sm">
          {slow ? (
            <>
              Voltando para {client.redirect_host}…{" "}
              <a href={leavingTo} className="font-medium underline underline-offset-4">
                Continuar
              </a>
            </>
          ) : null}
        </p>
      </ConsentCard>
    );
  }

  const header = (
    <div className="flex flex-col gap-1">
      <Heading>{consentTitle(client.name)}</Heading>
      {me.data ? <SignedInAs name={me.data.name} /> : null}
    </div>
  );

  if (companies.length === 0 || eligible.length === 0) {
    return (
      <ConsentCard>
        {header}
        {companies.length === 0 ? (
          <NoCompanyEnabled
            title="Nenhuma companhia liberada"
            text="Você ainda não faz parte de uma companhia."
            action={
              <Link href={CREATE_COMPANY_PATH} className="font-medium underline underline-offset-4">
                Criar uma companhia
              </Link>
            }
            denying={deny.isPending}
            onCancel={() => void handleCancel()}
          />
        ) : (
          <NoCompanyEnabled
            title="Nenhuma companhia liberada"
            text="O dono da companhia precisa ativar o assistente antes de você conectar."
            denying={deny.isPending}
            onCancel={() => void handleCancel()}
          />
        )}
        {failure ? <FailureAlert message={failure} /> : null}
      </ConsentCard>
    );
  }

  const question = multi ? COMPANIES_QUESTION : COMPANY_QUESTION;
  const scopeChoice = (company: AssistantAuthorizationCompany) => (
    <ScopeChoice
      companyName={company.name}
      options={offered}
      value={scopeOf(company)}
      onChange={(scope) => setScope(company, scope)}
      disabled={busy}
      controls={fullConsentId}
    />
  );
  const nameWithMark = (company: AssistantAuthorizationCompany) => (
    <span className="flex flex-wrap items-center gap-2 wrap-anywhere">
      {company.name}
      {company.owner ? <OwnerBadge /> : null}
    </span>
  );

  const companyChoice = multi ? (
    <fieldset
      ref={groupRef as Ref<HTMLFieldSetElement>}
      className="flex flex-col gap-2"
      aria-invalid={choiceError || undefined}
      aria-describedby={choiceError ? errorId : undefined}
    >
      <legend className="font-medium">{question}</legend>
      <p className="text-sm text-muted-foreground">{COMPANIES_HINT}</p>
      {eligible.map((company) => {
        const ticked = isTicked(company);
        const boxId = `${groupLabelId}-${company.id}`;
        return (
          <div key={company.id} className="flex flex-col gap-2 rounded-md border p-3">
            <div className="flex min-h-11 items-start gap-3">
              <Checkbox
                id={boxId}
                checked={ticked}
                disabled={busy}
                onCheckedChange={(value) => tick(company, value === true)}
                aria-expanded={ticked}
                aria-controls={ticked ? `${boxId}-scope` : undefined}
                className="mt-0.5"
              />
              <Label htmlFor={boxId} className="min-w-0 flex-1">
                {nameWithMark(company)}
              </Label>
            </div>
            {ticked ? <div id={`${boxId}-scope`}>{scopeChoice(company)}</div> : null}
          </div>
        );
      })}
    </fieldset>
  ) : many ? (
    <div className="flex flex-col gap-2">
      <p id={groupLabelId} className="font-medium">
        {question}
      </p>
      <RadioGroup
        ref={groupRef}
        value={selected[0]?.id ?? ""}
        onValueChange={(value) => {
          setChoiceError(false);
          setChoices({ [value]: defaultScope });
        }}
        disabled={busy}
        aria-labelledby={groupLabelId}
        aria-invalid={choiceError || undefined}
        aria-describedby={choiceError ? errorId : undefined}
        className="gap-1"
      >
        {eligible.map((company) => (
          <div key={company.id} className="flex min-h-11 items-start gap-3 rounded-md py-2">
            <RadioGroupItem id={`${groupLabelId}-${company.id}`} value={company.id} className="mt-0.5" />
            <Label htmlFor={`${groupLabelId}-${company.id}`}>{nameWithMark(company)}</Label>
          </div>
        ))}
      </RadioGroup>
      {selected[0] ? scopeChoice(selected[0]) : null}
    </div>
  ) : (
    <div ref={groupRef} className="flex flex-col gap-2">
      {eligible[0] ? (
        <div className="flex flex-col gap-2 rounded-md border p-3">
          <p className="font-medium">{nameWithMark(eligible[0])}</p>
          {scopeChoice(eligible[0])}
        </div>
      ) : null}
    </div>
  );

  const fullPoints = fullAccessPoints({
    full: fullCompanies.map((company) => company.name),
    read: readCompanies.map((company) => company.name),
    ownerFull: fullCompanies.filter((company) => company.owner).map((company) => company.name),
  });

  return (
    <ConsentCard>
      {header}
      {companyChoice}
      {choiceError ? (
        <p id={errorId} role="alert" className="text-sm text-destructive">
          {multi ? CHOOSE_COMPANIES_ERROR : CHOOSE_COMPANY_ERROR}
        </p>
      ) : null}
      {readOnlyRequest ? <p className="text-sm text-muted-foreground">{READ_ONLY_REQUEST_NOTE}</p> : null}
      {notEnabled.length > 0 ? (
        <div className="flex flex-col gap-1 text-sm text-muted-foreground">
          {notEnabled.map((company) => (
            <p key={company.id}>{notEnabledLine(company)}</p>
          ))}
        </div>
      ) : null}
      {replaces ? <p className="text-sm text-muted-foreground">{preTicked ? REPLACES_TICKED_TEXT : REPLACES_TEXT}</p> : null}
      {fullAccess ? (
        <Alert
          variant="warning"
          role="group"
          aria-labelledby={`${groupLabelId}-full`}
          id={fullConsentId}
        >
          <TriangleAlert aria-hidden="true" />
          <AlertTitle id={`${groupLabelId}-full`}>{FULL_ACCESS_TITLE}</AlertTitle>
          <AlertDescription>
            <ul aria-live="polite" className="list-disc pl-4">
              {fullPoints.map((point) => (
                <li key={point}>{point}</li>
              ))}
            </ul>
            <p className="mt-2 font-medium">{FULL_ACCESS_OUT_OF_SCOPE}</p>
          </AlertDescription>
        </Alert>
      ) : (
        <section aria-labelledby={`${groupLabelId}-out`} className="flex flex-col gap-2">
          <h2 id={`${groupLabelId}-out`} className="font-medium">
            Fica de fora
          </h2>
          <ul className="list-disc pl-5 text-sm">
            {[...OUT_OF_SCOPE, READ_ONLY_OUT_OF_SCOPE].map((item) => (
              <li key={item}>{item}</li>
            ))}
          </ul>
        </section>
      )}
      {readCompanies.length > 0 || selected.length === 0 ? (
        <Alert variant="info" role="status">
          <Info aria-hidden="true" />
          <AlertDescription className="flex flex-col gap-2">
            <p>{DATA_NOTICE}</p>
            {selected.length > 1 ? <p>{MULTI_COMPANY_NOTICE}</p> : null}
          </AlertDescription>
        </Alert>
      ) : null}
      <div className="flex flex-col gap-1 text-sm">
        <p>
          Pedido de <span className="font-medium wrap-anywhere">{client.redirect_host}</span>
        </p>
        <p className="text-muted-foreground">Você volta para {client.redirect_host} ao confirmar.</p>
      </div>
      {failure ? <FailureAlert message={failure} /> : null}
      <div className="flex flex-col-reverse gap-3 sm:flex-row sm:justify-between">
        <PendingButton
          type="button"
          variant="outline"
          pending={deny.isPending}
          pendingLabel="Cancelando…"
          disabled={busy}
          className="max-sm:h-11"
          onClick={() => void handleCancel()}
        >
          Cancelar
        </PendingButton>
        <PendingButton
          type="button"
          pending={consent.isPending}
          pendingLabel="Permitindo…"
          disabled={busy || !online}
          className="max-sm:h-11"
          onClick={() => void handleAllow()}
        >
          {fullAccess ? ALLOW_FULL_LABEL : ALLOW_LABEL}
        </PendingButton>
      </div>
    </ConsentCard>
  );
}

function FailureAlert({ message }: { message: string }) {
  return (
    <Alert variant="destructive" role="alert">
      <CircleAlert aria-hidden="true" />
      <AlertDescription>{message}</AlertDescription>
    </Alert>
  );
}

function LoadedConsent({ requestId }: { requestId: string }) {
  const authorization = useAssistantAuthorization(requestId);
  const [gone, setGone] = useState(false);

  if (gone || isGone(authorization.error)) return <InvalidRequest />;
  if (authorization.isPending) return <ConsentSkeleton />;
  if (!authorization.data) {
    return (
      <ConsentCard>
        <Heading>Conectar o assistente</Heading>
        <ErrorAlert
          message={errorMessage(authorization.error)}
          onRetry={() => void authorization.refetch()}
        />
      </ConsentCard>
    );
  }
  return (
    <Consent
      requestId={requestId}
      authorization={authorization.data}
      onGone={() => setGone(true)}
      onRefresh={() => authorization.refetch()}
    />
  );
}

export function AssistantConsentPage() {
  const requestId = useSearchParams().get("request");
  if (!requestId || requestId === INVALID_REQUEST_PARAM) return <InvalidRequest />;
  return <LoadedConsent key={requestId} requestId={requestId} />;
}
