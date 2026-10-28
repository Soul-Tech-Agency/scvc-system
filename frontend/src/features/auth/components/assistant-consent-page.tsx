"use client";

import { CircleAlert, Info, TriangleAlert } from "lucide-react";
import Link from "next/link";
import { useRouter, useSearchParams } from "next/navigation";
import { useEffect, useId, useRef, useState, type ReactNode } from "react";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { ErrorAlert } from "@/components/shared/error-state";
import { PendingButton } from "@/components/shared/pending-button";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Label } from "@/components/ui/label";
import { RadioGroup, RadioGroupItem } from "@/components/ui/radio-group";
import { Skeleton } from "@/components/ui/skeleton";
import { useSwitchActiveCompany } from "@/lib/account/company-choice";
import { removeCurrentSession, useEndSession } from "@/lib/account/end-session";
import { useMe } from "@/lib/account/queries";
import { useActiveCompanyId } from "@/lib/active-company";
import { errorMessage, isApiError, isHandledByTheShell } from "@/lib/api/api-error";
import { APP_NAME } from "@/lib/brand";
import { notify } from "@/lib/notify";
import { signInHref } from "@/lib/return-path";
import { COMPANY_SETTINGS_PATH, CREATE_COMPANY_PATH } from "@/lib/routes";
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
  FULL_ACCESS_POINTS,
  FULL_ACCESS_TITLE,
  FULL_SCOPE,
  ALLOW_FULL_LABEL,
  ALLOW_LABEL,
  READ_ONLY_REQUEST_NOTE,
} from "./assistant-scopes";

export const INVALID_REQUEST_PARAM = "invalid";
export const INVALID_TITLE = "Este pedido não vale mais";
export const INVALID_TEXT = "Volte ao Claude e toque em Conectar de novo.";
export const COMPANY_QUESTION = "Em qual companhia o assistente vai trabalhar?";
export const NOT_ENABLED_HINT = "O dono ainda não ativou o assistente nesta companhia.";
export const ENABLE_LINK = "Ativar em Dados da companhia";
export const CHOOSE_COMPANY_ERROR = "Escolha a companhia.";
export const DISABLED_NOW_TEXT = "O assistente foi desativado nesta companhia. Escolha outra.";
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

function defaultCompany(
  companies: readonly AssistantAuthorizationCompany[],
  activeId: string | null,
): string {
  const enabled = companies.filter((company) => company.assistant_enabled);
  const active = enabled.find((company) => company.id === activeId);
  if (active) return active.id;
  return enabled.length === 1 ? (enabled[0]?.id ?? "") : "";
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

function CompanyOption({
  company,
  hintId,
  onEnable,
}: {
  company: AssistantAuthorizationCompany;
  hintId: string;
  onEnable: (companyId: string) => void;
}) {
  const itemId = `${hintId}-item`;
  const disabled = !company.assistant_enabled;
  return (
    <div className="flex min-h-11 items-start gap-3 rounded-md py-2">
      <RadioGroupItem
        id={itemId}
        value={company.id}
        disabled={disabled}
        aria-describedby={disabled ? hintId : undefined}
        className="mt-0.5"
      />
      <div className="flex min-w-0 flex-col gap-1">
        <Label htmlFor={itemId} className="flex flex-wrap items-center gap-2 wrap-anywhere">
          {company.name}
          {disabled ? <Badge variant="outline">Não ativado</Badge> : null}
        </Label>
        {disabled ? (
          <p id={hintId} className="text-sm text-muted-foreground">
            {company.owner ? (
              <Button
                type="button"
                variant="link"
                className="h-auto p-0 text-left whitespace-normal max-md:min-h-11"
                onClick={() => onEnable(company.id)}
              >
                {ENABLE_LINK}
              </Button>
            ) : (
              NOT_ENABLED_HINT
            )}
          </p>
        ) : null}
      </div>
    </div>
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
  onRefresh: () => Promise<unknown>;
}) {
  const router = useRouter();
  const me = useMe();
  const online = useOnlineStatus();
  const activeId = useActiveCompanyId();
  const switchCompany = useSwitchActiveCompany();
  const consent = useConsentAssistant(requestId);
  const deny = useDenyAssistant(requestId);
  const groupLabelId = useId();
  const errorId = useId();
  const hintPrefix = useId();
  const groupRef = useRef<HTMLDivElement>(null);
  const { client, companies } = authorization;
  const asked = authorization.scopes.length > 0 ? authorization.scopes : [READ_SCOPE];
  const offered = ASSISTANT_SCOPES.filter((option) => asked.includes(option.value));
  const [scope, setScope] = useState<string>(() => offered[0]?.value ?? READ_SCOPE);
  const [companyId, setCompanyId] = useState(() => defaultCompany(companies, activeId));
  const [choiceError, setChoiceError] = useState(false);
  const [failure, setFailure] = useState<string | null>(null);
  const [leavingTo, setLeavingTo] = useState<string | null>(null);
  const [slow, setSlow] = useState(false);
  const fullAccess = scope === FULL_SCOPE;
  const busy = consent.isPending || deny.isPending || leavingTo !== null;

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

  const handleAllow = async () => {
    if (busy) return;
    setFailure(null);
    const chosen = companies.find((company) => company.id === companyId && company.assistant_enabled);
    if (!chosen) {
      setChoiceError(true);
      groupRef.current?.querySelector<HTMLButtonElement>('[role="radio"]:not(:disabled)')?.focus();
      return;
    }
    try {
      setLeavingTo(await consent.mutateAsync({ company_id: chosen.id, scope }));
    } catch (error) {
      if (isApiError(error) && (error.code === "assistant_disabled" || error.status === 403)) {
        setCompanyId("");
        setFailure(error.code === "assistant_disabled" ? DISABLED_NOW_TEXT : error.message);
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

  const handleEnable = (targetId: string) => {
    switchCompany(targetId);
    router.push(COMPANY_SETTINGS_PATH);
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

  const enabledCount = companies.filter((company) => company.assistant_enabled).length;
  const header = (
    <div className="flex flex-col gap-1">
      <Heading>{consentTitle(client.name)}</Heading>
      {me.data ? <SignedInAs name={me.data.name} /> : null}
    </div>
  );

  if (companies.length === 0 || enabledCount === 0) {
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

  return (
    <ConsentCard>
      {header}
      <div className="flex flex-col gap-2">
        <p id={groupLabelId} className="font-medium">
          {COMPANY_QUESTION}
        </p>
        <RadioGroup
          ref={groupRef}
          value={companyId}
          onValueChange={(value) => {
            setCompanyId(value);
            setChoiceError(false);
          }}
          disabled={busy}
          aria-labelledby={groupLabelId}
          aria-invalid={choiceError || undefined}
          aria-describedby={choiceError ? errorId : undefined}
          className="gap-1"
        >
          {companies.map((company) => (
            <CompanyOption
              key={company.id}
              company={company}
              hintId={`${hintPrefix}-${company.id}`}
              onEnable={handleEnable}
            />
          ))}
        </RadioGroup>
        {choiceError ? (
          <p id={errorId} role="alert" className="text-sm text-destructive">
            {CHOOSE_COMPANY_ERROR}
          </p>
        ) : null}
      </div>
      <section aria-labelledby={`${groupLabelId}-scope`} className="flex flex-col gap-2">
        <h2 id={`${groupLabelId}-scope`} className="font-medium">
          O que o assistente pode fazer
        </h2>
        {offered.length > 1 ? (
          <RadioGroup
            value={scope}
            onValueChange={setScope}
            disabled={busy}
            aria-labelledby={`${groupLabelId}-scope`}
            className="gap-1"
          >
            {offered.map((option) => (
              <div key={option.value} className="flex min-h-11 items-start gap-3 rounded-md py-2">
                <RadioGroupItem
                  id={`${groupLabelId}-scope-${option.value}`}
                  value={option.value}
                  aria-describedby={`${groupLabelId}-scope-${option.value}-text`}
                  aria-controls={option.value === FULL_SCOPE && fullAccess ? `${groupLabelId}-full-consent` : undefined}
                  className="mt-0.5"
                />
                <div className="flex min-w-0 flex-col gap-1">
                  <Label htmlFor={`${groupLabelId}-scope-${option.value}`}>{option.label}</Label>
                  <p id={`${groupLabelId}-scope-${option.value}-text`} className="text-sm text-muted-foreground">
                    {option.description}
                  </p>
                </div>
              </div>
            ))}
          </RadioGroup>
        ) : (
          <div className="flex flex-col items-start gap-2 rounded-md border p-3">
            <Badge variant="outline">{offered[0]?.label ?? ASSISTANT_SCOPES[0].label}</Badge>
            <p className="text-sm">{offered[0]?.description ?? ASSISTANT_SCOPES[0].description}</p>
            {offered.length <= 1 && !fullAccess && !asked.includes(FULL_SCOPE) ? (
              <p className="text-sm text-muted-foreground">{READ_ONLY_REQUEST_NOTE}</p>
            ) : null}
          </div>
        )}
      </section>
      {fullAccess ? (
        <Alert variant="warning" role="group" aria-labelledby={`${groupLabelId}-full`} id={`${groupLabelId}-full-consent`}>
          <TriangleAlert aria-hidden="true" />
          <AlertTitle id={`${groupLabelId}-full`}>{FULL_ACCESS_TITLE}</AlertTitle>
          <AlertDescription>
            <ul className="list-disc pl-4">
              {FULL_ACCESS_POINTS.map((point) => (
                <li key={point}>{point}</li>
              ))}
            </ul>
            <p className="mt-2 font-medium">{FULL_ACCESS_OUT_OF_SCOPE}</p>
          </AlertDescription>
        </Alert>
      ) : (
        <>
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
          <Alert variant="info" role="status">
            <Info aria-hidden="true" />
            <AlertDescription>{DATA_NOTICE}</AlertDescription>
          </Alert>
        </>
      )}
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
