"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useQueryClient } from "@tanstack/react-query";
import { Info } from "lucide-react";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { useId, useState, type ReactNode } from "react";
import { Controller, useForm, useWatch } from "react-hook-form";

import { RoleBadge } from "@/components/shared/company-badges";
import { ContactInput } from "@/components/shared/contact-input";
import { DocumentTitle } from "@/components/shared/document-title";
import { ErrorAlert } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { FocusedAlert, FocusedAlertAction } from "@/components/shared/focused-alert";
import { Form } from "@/components/shared/form";
import { FormActions } from "@/components/shared/form-actions";
import { FormField } from "@/components/shared/form-field";
import { Phone } from "@/components/shared/formatted-values";
import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { NotFoundState } from "@/components/shared/not-found-state";
import { PageBreadcrumb } from "@/components/shared/page-breadcrumb";
import { PageHeader } from "@/components/shared/page-header";
import { PermissionsField } from "@/components/shared/permissions-field";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { FieldDescription, FieldLegend, FieldSet } from "@/components/ui/field";
import { RadioGroup } from "@/components/ui/radio-group";
import { Skeleton } from "@/components/ui/skeleton";
import { useActiveCompany, useCanAny } from "@/lib/account/active-company-context";
import { errorMessage, isApiError, isExplainedRefusal } from "@/lib/api/api-error";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { notify } from "@/lib/notify";
import { usePermissionCatalog } from "@/lib/permission-catalog";
import { useSharingLinks } from "@/lib/sharing-links";
import { SharedAccountUseField } from "@/components/shared/shared-account-use-field";
import {
  ACCOUNTANT_PERMISSIONS,
  BANK_STATEMENT_PERMISSIONS,
  FISCAL_OWNER_GRANTED,
  LINKED_TICKET_UNDO_PERMISSION,
  MANUAL_TICKET_APPROVE_PERMISSION,
  MANUAL_TICKET_PERMISSION,
  PAYROLL_GUIDE_PERMISSION,
  SHARED_ACCOUNT_USE,
  SHAREHOLDER_PERMISSIONS,
  hasPermission,
  permissionLines,
} from "@/lib/permissions";

import {
  memberKeys,
  memberQueryOptions,
  useMember,
  useRegisterMember,
  useUpdateMember,
  type Member,
  type MemberRole,
  type UpdateMemberBody,
} from "../api/members";
import {
  memberAddSchema,
  memberEditSchema,
  type MemberFormInput,
  type MemberFormValues,
} from "../schemas/member-schema";
import { MEMBERS_PATH } from "./member-labels";
import { NoEmail } from "./no-email";
import { OwnerGrantedField } from "./owner-granted-field";
import { RadioChoice } from "./radio-choice";

export const ADD_MEMBER_TITLE = "Adicionar membro";
export const READ_ONLY_TEXT = "Você pode ver estes dados, mas não pode alterá-los.";
export const OWNER_ONLY_TEXT = "Só um dono pode tornar alguém dono.";
export const ACCOUNTANT_LABEL = "Contador";
export const ACCOUNTANT_HELP =
  "Marca o que o contador precisa para configurar os impostos: regras fiscais, perfis fiscais de cliente e dados fiscais dos produtos, além de ver os produtos e o perfil fiscal. Não desmarca nada, e você pode mudar depois.";
export const ACCOUNTANT_ANNOUNCEMENT = "Permissões do contador marcadas.";
export const OWNERS_HAVE_ALL = "Donos têm todas as permissões.";
const CONTACT_HELP =
  "A pessoa precisa ter uma conta confirmada. Se ainda não tem, peça para ela se cadastrar primeiro. Quem não tem e-mail usa só o celular.";
const ROLE_ANNOUNCEMENTS: Record<MemberRole, string> = {
  owner: "Donos têm todas as permissões",
  restricted: "Permissões escolhidas pela pessoa",
};
const PROBLEM_CODES = ["conflict", "forbidden", "last_owner"];

const API_ERRORS: ApiErrorOptions<MemberFormInput> = {
  codes: {
    user_not_found: "contact",
    member_already_exists: "contact",
    conflict: "none",
    forbidden: "none",
    last_owner: "none",
    network: "alert",
  },
};

const TRAIL = [{ label: "Membros", href: MEMBERS_PATH }] as const;

type Problem = { code: string; message: string; aboutPermissions: boolean };

function defaultsOf(member: Member | null): MemberFormInput {
  return {
    contact: "",
    role: member?.role ?? "restricted",
    permissions: member?.role === "restricted" ? [...member.permissions] : [],
  };
}

function samePermissions(left: readonly string[], right: readonly string[]): boolean {
  const known = new Set(left);
  return left.length === right.length && right.every((code) => known.has(code));
}

function changesOf(base: Member, values: MemberFormValues): UpdateMemberBody {
  const body: UpdateMemberBody = {};
  if (values.role !== base.role) body.role = values.role;
  if (values.role === "restricted" && !samePermissions(base.permissions, values.permissions)) {
    body.permissions = values.permissions;
  }
  return body;
}

function MemberFormSkeleton() {
  return (
    <div role="status" aria-busy="true" className="flex flex-col gap-6">
      <span className="sr-only">Carregando…</span>
      <div className="flex flex-col gap-3">
        <Skeleton className="h-6" />
        <Skeleton className="h-6" />
        <Skeleton className="h-6" />
      </div>
      <Skeleton className="h-20" />
      <Skeleton className="h-64" />
    </div>
  );
}

function IdentityRows({ member }: { member: Member }) {
  return (
    <LabeledValueList>
      <LabeledValue label="Nome" value={member.name} />
      <LabeledValue label="E-mail" value={member.email ?? <NoEmail />} />
      <LabeledValue label="Celular" value={<Phone value={member.phone} />} />
    </LabeledValueList>
  );
}

function MemberForm({ member }: { member: Member | null }) {
  const router = useRouter();
  const queryClient = useQueryClient();
  const active = useActiveCompany();
  const membership = active?.membership;
  const isOwner = membership?.role === "owner";
  const isGrainMerchant = active?.company.kind === "grain_merchant";
  const register = useRegisterMember();
  const update = useUpdateMember(member?.id ?? "");
  const [base, setBase] = useState(member);
  const catalog = usePermissionCatalog(undefined, base?.permissions);
  const [problem, setProblem] = useState<Problem | null>(null);
  const [announcement, setAnnouncement] = useState("");
  const form = useForm<MemberFormInput, unknown, MemberFormValues>({
    resolver: zodResolver(member ? memberEditSchema : memberAddSchema),
    mode: "onTouched",
    defaultValues: defaultsOf(member),
  });
  const role = useWatch({ control: form.control, name: "role" });
  const permissionCatalog = catalog.data?.data;
  const shareholderPermissions =
    isGrainMerchant && permissionCatalog
      ? SHAREHOLDER_PERMISSIONS.filter((permission) => permissionCatalog.includes(permission.code))
      : [];
  const hasSharedAccount = Boolean(permissionCatalog?.includes(SHARED_ACCOUNT_USE));
  const ownerGrantedPermissions = [
    ...shareholderPermissions,
    ...[
      ...BANK_STATEMENT_PERMISSIONS,
      MANUAL_TICKET_PERMISSION,
      MANUAL_TICKET_APPROVE_PERMISSION,
      LINKED_TICKET_UNDO_PERMISSION,
      PAYROLL_GUIDE_PERMISSION,
    ].filter((permission) => permissionCatalog?.includes(permission.code)),
  ];
  const canOfferAccountant =
    isOwner && ACCOUNTANT_PERMISSIONS.every((code) => permissionCatalog?.includes(code));
  const accountantHelpId = useId();
  const grantable = isOwner
    ? "all"
    : (membership?.effective_permissions ?? membership?.permissions ?? []).filter(
        (code) => !FISCAL_OWNER_GRANTED.includes(code) || base?.permissions.includes(code),
      );
  const links = useSharingLinks({ enabled: isOwner && Boolean(permissionCatalog?.includes(SHARED_ACCOUNT_USE)) });

  const reload = async () => {
    if (!base) {
      await queryClient.invalidateQueries({ queryKey: memberKeys.all });
      return;
    }
    const fresh = await queryClient.fetchQuery({ ...memberQueryOptions(base.id), staleTime: 0 });
    setBase(fresh);
    form.reset(defaultsOf(fresh));
  };

  const refresh = async () => {
    try {
      await reload();
      setProblem(null);
    } catch (error) {
      notify.error(errorMessage(error));
    }
  };

  const onSubmit = async (values: MemberFormValues) => {
    setProblem(null);
    try {
      if (!base) {
        await register.mutateAsync({
          contact: values.contact,
          role: values.role,
          ...(values.role === "restricted" ? { permissions: values.permissions } : {}),
        });
      } else {
        const body = changesOf(base, values);
        if (Object.keys(body).length > 0) {
          await update.mutateAsync({
            ...body,
            current_role: base.role,
            current_permissions: base.permissions,
          });
        }
      }
    } catch (error) {
      if (isApiError(error) && PROBLEM_CODES.includes(error.code)) {
        const aboutPermissions = values.role === "restricted" && isExplainedRefusal(error);
        setProblem({ code: error.code, message: error.message, aboutPermissions });
        if (error.code === "last_owner") form.setValue("role", "owner");
        if (error.code === "forbidden" && base && !aboutPermissions) void reload().catch(() => undefined);
      }
      throw error;
    }
    notify.success(base ? "Alterações salvas." : "Membro adicionado.");
    router.push(MEMBERS_PATH);
  };

  return (
    <Form form={form} onSubmit={onSubmit} apiErrors={API_ERRORS}>
      {problem && !problem.aboutPermissions ? (
        <FocusedAlert
          message={problem.message}
          action={
            problem.code === "conflict" ? (
              <FocusedAlertAction onClick={() => void refresh()}>Atualizar</FocusedAlertAction>
            ) : undefined
          }
        />
      ) : null}
      {base ? (
        <IdentityRows member={base} />
      ) : (
        <FormField
          control={form.control}
          name="contact"
          label="E-mail ou celular da pessoa"
          description={CONTACT_HELP}
          errorHint={(type) =>
            type === "member_already_exists" ? (
              <Link
                href={MEMBERS_PATH}
                className="text-foreground underline underline-offset-4"
              >
                Ver membros
              </Link>
            ) : null
          }
          render={({ field, controlProps }) => (
            <ContactInput {...controlProps} {...field} autoComplete="off" autoFocus />
          )}
        />
      )}
      <Controller
        control={form.control}
        name="role"
        render={({ field }) => (
          <FieldSet className="gap-0">
            <FieldLegend variant="label">Perfil</FieldLegend>
            <RadioGroup
              ref={field.ref}
              name={field.name}
              value={field.value}
              onValueChange={(value) => {
                field.onChange(value);
                field.onBlur();
                setAnnouncement(value === "owner" ? ROLE_ANNOUNCEMENTS.owner : ROLE_ANNOUNCEMENTS.restricted);
              }}
              className="grid gap-2 sm:grid-cols-2"
            >
              <RadioChoice
                value="owner"
                label="Dono"
                disabled={!isOwner}
                description={
                  <>
                    <span className="block">Tem todas as permissões e decide quem mais é dono.</span>
                    {isOwner ? null : <span className="mt-1 block">{OWNER_ONLY_TEXT}</span>}
                  </>
                }
                showCheck
                className="min-h-18"
              />
              <RadioChoice
                value="restricted"
                label="Restringido"
                description="Só acessa o que você marcar abaixo."
                showCheck
                className="min-h-18"
              />
            </RadioGroup>
          </FieldSet>
        )}
      />
      <p aria-live="polite" className="sr-only">
        {announcement}
      </p>
      {problem?.aboutPermissions ? <FocusedAlert message={problem.message} /> : null}
      {role === "owner" ? (
        <Alert variant="info" role="note">
          <Info aria-hidden="true" />
          <AlertDescription>{OWNERS_HAVE_ALL}</AlertDescription>
        </Alert>
      ) : permissionCatalog ? (
        <Controller
          control={form.control}
          name="permissions"
          render={({ field, fieldState }) => (
            <div className="flex flex-col gap-4">
              {canOfferAccountant ? (
                <div className="flex flex-col items-start gap-2">
                  <Button
                    type="button"
                    variant="outline"
                    aria-describedby={accountantHelpId}
                    className="max-md:h-11 max-md:w-full"
                    onClick={() => {
                      const chosen = new Set([...field.value, ...ACCOUNTANT_PERMISSIONS]);
                      field.onChange([
                        ...(permissionCatalog ?? []).filter((code) => chosen.has(code)),
                        ...field.value.filter((code) => !permissionCatalog?.includes(code)),
                      ]);
                      setAnnouncement(ACCOUNTANT_ANNOUNCEMENT);
                    }}
                  >
                    {ACCOUNTANT_LABEL}
                  </Button>
                  <FieldDescription id={accountantHelpId}>{ACCOUNTANT_HELP}</FieldDescription>
                </div>
              ) : null}
              <PermissionsField
                ref={field.ref}
                catalog={permissionCatalog}
                implied={catalog.data?.implied}
                notConfigured={catalog.data?.not_configured}
                value={field.value}
                onChange={field.onChange}
                grantable={grantable}
                error={fieldState.error?.message}
                footer={
                  hasSharedAccount || ownerGrantedPermissions.length > 0 ? (
                    <>
                      {hasSharedAccount ? (
                        <SharedAccountUseField
                          checked={field.value.includes(SHARED_ACCOUNT_USE)}
                          canGrant={isOwner}
                          noLink={isOwner && links.isSuccess && links.data.length === 0}
                          onChange={(checked) =>
                            field.onChange(
                              checked
                                ? [...field.value, SHARED_ACCOUNT_USE]
                                : field.value.filter((code) => code !== SHARED_ACCOUNT_USE),
                            )
                          }
                        />
                      ) : null}
                      {ownerGrantedPermissions.map((permission) => (
                        <OwnerGrantedField
                          key={permission.code}
                          permission={permission}
                          checked={field.value.includes(permission.code)}
                          canGrant={isOwner}
                          onChange={(checked) =>
                            field.onChange(
                              checked
                                ? [...field.value, permission.code]
                                : field.value.filter((code) => code !== permission.code),
                            )
                          }
                        />
                      ))}
                    </>
                  ) : null
                }
              />
            </div>
          )}
        />
      ) : catalog.isPending ? (
        <div role="status" aria-busy="true">
          <span className="sr-only">Carregando…</span>
          <Skeleton className="h-64" />
        </div>
      ) : (
        <ErrorAlert message={errorMessage(catalog.error)} onRetry={() => void catalog.refetch()} />
      )}
      <FormActions
        submitLabel={base ? "Salvar" : ADD_MEMBER_TITLE}
        pendingLabel={base ? "Salvando…" : "Adicionando…"}
        onCancel={() => router.push(MEMBERS_PATH)}
      />
    </Form>
  );
}

function ReadOnlyMember({ member }: { member: Member }) {
  const lines = permissionLines(member.permissions);
  return (
    <div className="flex flex-col gap-6">
      <Alert variant="info" role="status">
        <Info aria-hidden="true" />
        <AlertDescription>{READ_ONLY_TEXT}</AlertDescription>
      </Alert>
      <LabeledValueList>
        <LabeledValue label="Nome" value={member.name} />
        <LabeledValue label="E-mail" value={member.email ?? <NoEmail />} />
        <LabeledValue label="Celular" value={<Phone value={member.phone} />} />
        <LabeledValue label="Perfil" value={<RoleBadge role={member.role} />} />
        <LabeledValue
          label="Permissões"
          value={
            member.role === "owner" ? (
              "Todas"
            ) : lines.length === 0 ? (
              "Nenhuma"
            ) : (
              <ul className="flex flex-col gap-1">
                {lines.map((line) => (
                  <li key={line}>{line}</li>
                ))}
              </ul>
            )
          }
        />
      </LabeledValueList>
    </div>
  );
}

function Shell({ title, children }: { title: string; children: ReactNode }) {
  return (
    <div className="mx-auto w-full max-w-3xl">
      <PageHeader title={title} breadcrumb={<PageBreadcrumb trail={TRAIL} current={title} />} />
      {children}
    </div>
  );
}

export function MemberAddPage() {
  const canCreate = useCanAny("member:create");
  if (!canCreate) return <ForbiddenState />;
  return (
    <Shell title={ADD_MEMBER_TITLE}>
      <MemberForm member={null} />
    </Shell>
  );
}

function MemberEditor({ id }: { id: string }) {
  const membership = useActiveCompany()?.membership;
  const query = useMember(id);
  const status = query.isLoadingError && isApiError(query.error) ? query.error.status : null;

  if (status === 403) return <ForbiddenState />;
  if (status === 404) return <NotFoundState listName="membros" listHref={MEMBERS_PATH} />;

  if (!query.data) {
    return (
      <div className="mx-auto w-full max-w-3xl">
        <div className="pb-6">
          <Skeleton className="h-8 w-56" />
        </div>
        {query.isPending ? (
          <MemberFormSkeleton />
        ) : (
          <ErrorAlert message={errorMessage(query.error)} onRetry={() => void query.refetch()} />
        )}
      </div>
    );
  }

  const member = query.data;
  const isOwner = membership?.role === "owner";
  const canEdit =
    hasPermission(membership, "member:update") && (isOwner || member.role !== "owner");

  return (
    <Shell title={member.name}>
      <DocumentTitle title={member.name} />
      {canEdit ? <MemberForm key={member.id} member={member} /> : <ReadOnlyMember member={member} />}
    </Shell>
  );
}

export function MemberEditPage({ id }: { id: string }) {
  const canOpen = useCanAny(["member:read", "member:update"]);
  if (!canOpen) return <ForbiddenState />;
  return <MemberEditor id={id} />;
}
