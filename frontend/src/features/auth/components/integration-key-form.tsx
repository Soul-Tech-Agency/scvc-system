"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useQueryClient } from "@tanstack/react-query";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { useCallback, useId, useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { Controller, useForm, type Control, type UseFormReturn } from "react-hook-form";

import { DocumentTitle } from "@/components/shared/document-title";
import { ErrorAlert } from "@/components/shared/error-state";
import { FocusedAlert, FocusedAlertAction } from "@/components/shared/focused-alert";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { Form } from "@/components/shared/form";
import { FormActions } from "@/components/shared/form-actions";
import { FormField } from "@/components/shared/form-field";
import { DateTime } from "@/components/shared/formatted-values";
import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { NotFoundState } from "@/components/shared/not-found-state";
import { PageBreadcrumb } from "@/components/shared/page-breadcrumb";
import { PageHeader } from "@/components/shared/page-header";
import { PermissionsField } from "@/components/shared/permissions-field";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Skeleton } from "@/components/ui/skeleton";
import { useActiveCompany, useCan, useCanAny } from "@/lib/account/active-company-context";
import { companyQueryOptions } from "@/lib/account/queries";
import { errorMessage, isApiError, isExplainedRefusal } from "@/lib/api/api-error";
import { focusPageHeading } from "@/lib/focus-page-heading";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { notify } from "@/lib/notify";
import { usePermissionCatalog } from "@/lib/permission-catalog";
import { FISCAL_OWNER_GRANTED, MANUAL_TICKET_APPROVE, hasPermission, permissionLines } from "@/lib/permissions";

import {
  integrationKeyQueryOptions,
  useIntegrationKey,
  useRegisterIntegrationKey,
  useUpdateIntegrationKey,
  type IntegrationKey,
  type UpdateIntegrationKeyBody,
} from "../api/integration-keys";
import {
  integrationKeySchema,
  type IntegrationKeyFormInput,
  type IntegrationKeyFormValues,
} from "../schemas/integration-key-schema";
import { CreatedKeyDialog, type CreatedKey } from "./created-key-dialog";
import {
  INTEGRATION_KEYS_PATH,
  INTEGRATION_KEYS_TITLE,
  KEYS_LIST_NAME,
  KEY_RESOURCE,
  NEW_INTEGRATION_KEY_TITLE,
} from "./integration-key-labels";
import { KeyEnding, PermissionsText, ReadOnlyNotice } from "./integration-key-parts";
import { RevokeKeyDialog } from "./revoke-key-dialog";

export const NAME_LABEL = "Nome da chave";
export const NAME_PLACEHOLDER = "Ex.: Automação da balança";
export const NO_KEY_PERMISSIONS_HELP = "Chaves de integração não podem gerenciar outras chaves.";
export const SEND_TICKETS_HELP =
  'Um ticket enviado por uma chave entra no estoque sem aprovação. Por isso, só um dono ou quem aprova ticket manual pode dar a uma chave a permissão "Criar" em Tickets.';
export const BACK_TO_KEYS = "Voltar para chaves";
export const RETRY_LABEL = "Tentar de novo";
export const UNTICKED_NOTICE = "Algumas permissões foram desmarcadas porque você não as tem mais.";
export const SEND_TICKETS_UNTICKED_NOTICE = '"Criar" em Tickets foi desmarcado.';

const TRAIL = [{ label: INTEGRATION_KEYS_TITLE, href: INTEGRATION_KEYS_PATH }] as const;
const SEND_TICKETS = "ticket:create";
const EXCLUDED_RESOURCES = [
  KEY_RESOURCE,
  "camera",
  "manual_ticket",
  "linked_ticket",
  "printable_form",
  "printable_form_template",
  "input_receipt",
];
const CREATE_PROBLEMS = ["conflict", "forbidden"];
const EDIT_PROBLEMS = ["conflict", "forbidden", "not_found"];
const REFRESH_LABEL = "Atualizar";

const CREATE_ERRORS: ApiErrorOptions<IntegrationKeyFormInput> = {
  codes: {
    integration_key_name_in_use: "name",
    integration_key_limit: "alert",
    conflict: "none",
    forbidden: "none",
  },
};

const EDIT_ERRORS: ApiErrorOptions<IntegrationKeyFormInput> = {
  codes: { ...CREATE_ERRORS.codes, not_found: "none" },
};

type Problem = { code: string; message: string; aboutPermissions: boolean; notice?: string };

function problemOf(error: unknown, codes: readonly string[]): Problem | null {
  return isApiError(error) && codes.includes(error.code)
    ? { code: error.code, message: error.message, aboutPermissions: isExplainedRefusal(error) }
    : null;
}

function samePermissions(left: readonly string[], right: readonly string[]): boolean {
  const known = new Set(left);
  return left.length === right.length && right.every((code) => known.has(code));
}

function changesOf(base: IntegrationKey, values: IntegrationKeyFormValues): UpdateIntegrationKeyBody {
  const body: UpdateIntegrationKeyBody = {};
  if (values.name !== base.name) body.name = values.name;
  if (!samePermissions(base.permissions, values.permissions)) body.permissions = values.permissions;
  return body;
}

function defaultsOf(integrationKey: IntegrationKey | null): IntegrationKeyFormInput {
  return {
    name: integrationKey?.name ?? "",
    permissions: integrationKey ? [...integrationKey.permissions] : [],
  };
}

function useUntickLost(
  form: UseFormReturn<IntegrationKeyFormInput, unknown, IntegrationKeyFormValues>,
  before: readonly string[] = [],
) {
  const queryClient = useQueryClient();
  const companyId = useActiveCompany()?.company.id ?? null;
  return async (onlySendTickets: boolean): Promise<string | undefined> => {
    if (!companyId) return undefined;
    const fresh = await queryClient
      .fetchQuery({ ...companyQueryOptions(companyId), staleTime: 0 })
      .catch(() => null);
    const membership = fresh?.membership;
    if (!membership || membership.role === "owner") return undefined;
    const held = new Set(membership.effective_permissions ?? membership.permissions);
    const maySend = before.includes(SEND_TICKETS) || hasPermission(membership, MANUAL_TICKET_APPROVE);
    const current = form.getValues("permissions");
    const kept = current.filter((code) => (onlySendTickets || held.has(code)) && (code !== SEND_TICKETS || maySend));
    if (kept.length === current.length) return undefined;
    form.setValue("permissions", kept, { shouldDirty: true });
    return onlySendTickets ? SEND_TICKETS_UNTICKED_NOTICE : UNTICKED_NOTICE;
  };
}

function MatrixSkeleton() {
  return (
    <div role="status" aria-busy="true">
      <span className="sr-only">Carregando…</span>
      <Skeleton className="h-64" />
    </div>
  );
}

function KeyFields({
  control,
  held,
  autoFocus,
  disabled,
  problem,
}: {
  control: Control<IntegrationKeyFormInput, unknown, IntegrationKeyFormValues>;
  held?: readonly string[];
  autoFocus: boolean;
  disabled: boolean;
  problem: Problem | null;
}) {
  const membership = useActiveCompany()?.membership;
  const catalog = usePermissionCatalog(undefined, held);
  const isOwner = membership?.role === "owner";
  const canSend = useCan(SEND_TICKETS);
  const canApprove = useCan(MANUAL_TICKET_APPROVE);
  const sendingBlocked = canSend && !canApprove && !held?.includes(SEND_TICKETS);
  const ownGrants = (membership?.effective_permissions ?? membership?.permissions ?? []).filter(
    (code) => !FISCAL_OWNER_GRANTED.includes(code) && !(sendingBlocked && code === SEND_TICKETS),
  );
  return (
    <>
      <FormField
        control={control}
        name="name"
        label={NAME_LABEL}
        render={({ field, controlProps }) => (
          <Input
            {...controlProps}
            {...field}
            placeholder={NAME_PLACEHOLDER}
            autoComplete="off"
            autoFocus={autoFocus}
          />
        )}
      />
      {problem?.aboutPermissions ? <FocusedAlert message={problem.message} hint={problem.notice} /> : null}
      {catalog.data ? (
        <Controller
          control={control}
          name="permissions"
          render={({ field, fieldState }) => (
            <PermissionsField
              ref={field.ref}
              catalog={catalog.data.data.filter(
                (code) => !FISCAL_OWNER_GRANTED.includes(code) || held?.includes(code),
              )}
              value={field.value}
              onChange={field.onChange}
              grantable={isOwner ? "all" : [...ownGrants, ...field.value]}
              notGrantableReasons={sendingBlocked ? { [SEND_TICKETS]: SEND_TICKETS_HELP } : undefined}
              excludeResources={EXCLUDED_RESOURCES}
              disabled={disabled}
              error={fieldState.error?.message}
              description={NO_KEY_PERMISSIONS_HELP}
            />
          )}
        />
      ) : catalog.isPending ? (
        <MatrixSkeleton />
      ) : (
        <ErrorAlert message={errorMessage(catalog.error)} onRetry={() => void catalog.refetch()} />
      )}
    </>
  );
}

function CreateKeyForm({ onKeyLeft }: { onKeyLeft: () => void }) {
  const router = useRouter();
  const formId = useId();
  const register = useRegisterIntegrationKey();
  const [problem, setProblem] = useState<Problem | null>(null);
  const [created, setCreated] = useState<CreatedKey | null>(null);
  const [locked, setLocked] = useState(false);
  const revealed = useRef(false);
  const form = useForm<IntegrationKeyFormInput, unknown, IntegrationKeyFormValues>({
    resolver: zodResolver(integrationKeySchema),
    mode: "onTouched",
    defaultValues: defaultsOf(null),
  });
  const untickLost = useUntickLost(form);

  useLayoutEffect(
    () => () => {
      if (!revealed.current) return;
      revealed.current = false;
      setCreated(null);
      onKeyLeft();
    },
    [onKeyLeft],
  );

  const reveal = (key: string, integrationKey: IntegrationKey) => {
    revealed.current = true;
    setLocked(true);
    setCreated({ name: integrationKey.name, key });
  };

  const onSubmit = async (values: IntegrationKeyFormValues) => {
    setProblem(null);
    try {
      await register.mutateAsync({
        body: { name: values.name, permissions: values.permissions },
        onKey: reveal,
      });
    } catch (error) {
      const next = problemOf(error, CREATE_PROBLEMS);
      const notice = next?.code === "forbidden" ? await untickLost(next.aboutPermissions) : undefined;
      setProblem(next && { ...next, notice });
      throw error;
    }
  };

  const retry = () => {
    const element = document.getElementById(formId);
    if (element instanceof HTMLFormElement) element.requestSubmit();
  };

  const finish = () => {
    setCreated(null);
    notify.success("Chave criada.");
    router.push(INTEGRATION_KEYS_PATH);
  };

  return (
    <>
      <Form id={formId} form={form} onSubmit={onSubmit} apiErrors={CREATE_ERRORS}>
        <fieldset disabled={locked} className="flex min-w-0 flex-col gap-8">
          {problem && !problem.aboutPermissions ? (
            <FocusedAlert
              message={problem.message}
              hint={problem.notice}
              action={
                problem.code === "conflict" ? (
                  <FocusedAlertAction onClick={retry}>{RETRY_LABEL}</FocusedAlertAction>
                ) : null
              }
            />
          ) : null}
          <KeyFields control={form.control} autoFocus disabled={locked} problem={problem} />
          <FormActions
            submitLabel="Criar chave"
            pendingLabel="Criando chave…"
            onCancel={() => router.push(INTEGRATION_KEYS_PATH)}
          />
        </fieldset>
      </Form>
      <CreatedKeyDialog
        created={created}
        onDone={finish}
        onCloseAutoFocus={(event) => {
          event.preventDefault();
          focusPageHeading();
        }}
      />
    </>
  );
}

function IdentityRows({ integrationKey }: { integrationKey: IntegrationKey }) {
  return (
    <>
      <LabeledValue
        label="Final da chave"
        value={<KeyEnding lastFour={integrationKey.last_four} />}
      />
      <LabeledValue label="Criada em" value={<DateTime value={integrationKey.created_at} />} />
    </>
  );
}

function EditKeyForm({ integrationKey, onGone }: { integrationKey: IntegrationKey; onGone: () => void }) {
  const router = useRouter();
  const queryClient = useQueryClient();
  const update = useUpdateIntegrationKey(integrationKey.id);
  const [base, setBase] = useState(integrationKey);
  const [problem, setProblem] = useState<Problem | null>(null);
  const form = useForm<IntegrationKeyFormInput, unknown, IntegrationKeyFormValues>({
    resolver: zodResolver(integrationKeySchema),
    mode: "onTouched",
    defaultValues: defaultsOf(integrationKey),
  });
  const untickLost = useUntickLost(form, base.permissions);

  const reload = async () => {
    const fresh = await queryClient.fetchQuery({
      ...integrationKeyQueryOptions(base.id),
      staleTime: 0,
    });
    setBase(fresh);
    form.reset(defaultsOf(fresh));
  };

  const refresh = async () => {
    try {
      await reload();
      setProblem(null);
    } catch (error) {
      if (isApiError(error) && error.status === 404) onGone();
      else notify.error(errorMessage(error));
    }
  };

  const onSubmit = async (values: IntegrationKeyFormValues) => {
    setProblem(null);
    const body = changesOf(base, values);
    try {
      if (Object.keys(body).length > 0) {
        await update.mutateAsync({
          ...body,
          current_name: base.name,
          current_permissions: base.permissions,
        });
      }
    } catch (error) {
      const next = problemOf(error, EDIT_PROBLEMS);
      const notice = next?.aboutPermissions ? await untickLost(true) : undefined;
      setProblem(next && { ...next, notice });
      if (next?.code === "forbidden" && !next.aboutPermissions) void reload().catch(() => undefined);
      throw error;
    }
    notify.success("Alterações salvas.");
    router.push(INTEGRATION_KEYS_PATH);
  };

  return (
    <Form form={form} onSubmit={onSubmit} apiErrors={EDIT_ERRORS}>
      {problem && !problem.aboutPermissions ? (
        <FocusedAlert
          message={problem.message}
          action={
            problem.code === "conflict" ? (
              <FocusedAlertAction onClick={() => void refresh()}>{REFRESH_LABEL}</FocusedAlertAction>
            ) : problem.code === "not_found" ? (
              <FocusedAlertAction asChild>
                <Link href={INTEGRATION_KEYS_PATH}>{BACK_TO_KEYS}</Link>
              </FocusedAlertAction>
            ) : null
          }
        />
      ) : null}
      <LabeledValueList>
        <IdentityRows integrationKey={base} />
      </LabeledValueList>
      <KeyFields control={form.control} held={base.permissions} autoFocus={false} disabled={false} problem={problem} />
      <FormActions
        submitLabel="Salvar"
        pendingLabel="Salvando…"
        onCancel={() => router.push(INTEGRATION_KEYS_PATH)}
      />
    </Form>
  );
}

function ReadOnlyKey({ integrationKey }: { integrationKey: IntegrationKey }) {
  return (
    <div className="flex flex-col gap-6">
      <ReadOnlyNotice />
      <LabeledValueList>
        <LabeledValue label="Nome" value={integrationKey.name} />
        <IdentityRows integrationKey={integrationKey} />
        <LabeledValue
          label="Permissões"
          value={<PermissionsText lines={permissionLines(integrationKey.permissions)} />}
        />
      </LabeledValueList>
    </div>
  );
}

function Shell({
  title,
  actions,
  children,
}: {
  title: string;
  actions?: ReactNode;
  children: ReactNode;
}) {
  return (
    <div className="mx-auto w-full max-w-3xl">
      <PageHeader
        title={title}
        breadcrumb={<PageBreadcrumb trail={TRAIL} current={title} />}
        actions={actions}
      />
      {children}
    </div>
  );
}

function EditSkeleton() {
  return (
    <div className="mx-auto w-full max-w-3xl">
      <div className="flex flex-col gap-3 pb-6">
        <Skeleton className="h-5 w-48 max-w-full" />
        <Skeleton data-testid="title-skeleton" className="h-8 w-56 max-w-full" />
      </div>
      <div role="status" aria-busy="true" className="flex flex-col gap-8">
        <span className="sr-only">Carregando…</span>
        <div className="flex flex-col gap-3">
          <Skeleton className="h-6" />
          <Skeleton className="h-6" />
        </div>
        <div className="flex flex-col gap-2">
          <Skeleton className="h-4 w-32" />
          <Skeleton className="h-10" />
        </div>
        <Skeleton className="h-64" />
      </div>
    </div>
  );
}

function KeyEditor({ id }: { id: string }) {
  const router = useRouter();
  const query = useIntegrationKey(id);
  const canUpdate = useCan("integration_key:update");
  const canDelete = useCan("integration_key:delete");
  const [confirming, setConfirming] = useState(false);
  const [gone, setGone] = useState(false);
  const status = query.isLoadingError && isApiError(query.error) ? query.error.status : null;

  if (status === 403) return <ForbiddenState />;
  if (gone || status === 404) return <NotFoundState listName={KEYS_LIST_NAME} listHref={INTEGRATION_KEYS_PATH} />;
  if (query.isPending) return <EditSkeleton />;
  if (!query.data) {
    return (
      <div className="mx-auto w-full max-w-3xl">
        <PageHeader title={INTEGRATION_KEYS_TITLE} />
        <ErrorAlert message={errorMessage(query.error)} onRetry={() => void query.refetch()} />
      </div>
    );
  }

  const integrationKey = query.data;
  const leave = () => router.push(INTEGRATION_KEYS_PATH);
  return (
    <Shell
      title={integrationKey.name}
      actions={
        canDelete ? (
          <Button
            type="button"
            variant="outline"
            className="border-destructive text-destructive hover:text-destructive max-sm:w-full"
            onClick={() => setConfirming(true)}
          >
            Revogar chave
          </Button>
        ) : null
      }
    >
      <DocumentTitle title={integrationKey.name} />
      {canUpdate ? (
        <EditKeyForm key={integrationKey.id} integrationKey={integrationKey} onGone={() => setGone(true)} />
      ) : (
        <ReadOnlyKey integrationKey={integrationKey} />
      )}
      <RevokeKeyDialog
        target={integrationKey}
        open={confirming}
        onOpenChange={setConfirming}
        onRevoked={leave}
        onGone={leave}
      />
    </Shell>
  );
}

export function IntegrationKeyCreatePage() {
  const canCreate = useCan("integration_key:create");
  const [attempt, setAttempt] = useState(0);
  const startOver = useCallback(() => setAttempt((count) => count + 1), []);
  if (!canCreate) return <ForbiddenState />;
  return (
    <Shell title={NEW_INTEGRATION_KEY_TITLE}>
      <CreateKeyForm key={attempt} onKeyLeft={startOver} />
    </Shell>
  );
}

export function IntegrationKeyEditPage({ id }: { id: string }) {
  const canOpen = useCanAny(["integration_key:read", "integration_key:update"]);
  if (!canOpen) return <ForbiddenState />;
  return <KeyEditor id={id} />;
}
