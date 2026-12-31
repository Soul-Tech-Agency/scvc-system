"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useQueryClient } from "@tanstack/react-query";
import { CircleAlert, Info } from "lucide-react";
import { useRouter } from "next/navigation";
import { useEffect, useState } from "react";
import { useForm } from "react-hook-form";

import { DocumentTitle } from "@/components/shared/document-title";
import { ErrorAlert } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { Form } from "@/components/shared/form";
import { FormActions } from "@/components/shared/form-actions";
import { FormField } from "@/components/shared/form-field";
import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { NotFoundState } from "@/components/shared/not-found-state";
import { PageBreadcrumb } from "@/components/shared/page-breadcrumb";
import { PageHeader } from "@/components/shared/page-header";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Skeleton } from "@/components/ui/skeleton";
import { useActiveCompany, useCan } from "@/lib/account/active-company-context";
import { useMe } from "@/lib/account/queries";
import { errorMessage, isApiError } from "@/lib/api/api-error";
import { sayReadError } from "@/lib/api/say-read-error";
import { focusPageHeading } from "@/lib/focus-page-heading";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { notify } from "@/lib/notify";
import { hasPermission } from "@/lib/permissions";

import { responsibleKeys } from "../api/keys";
import { TICKET_READ, useEligibleResponsibles } from "../api/responsibles";
import {
  scaleQueryOptions,
  useRegisterScale,
  useScale,
  useUpdateScale,
  type Scale,
  type UpdateScaleBody,
} from "../api/scales";
import { EX_MEMBER, REFRESH_LABEL, SCALES_PATH, scaleHref } from "../lib/labels";
import { isForbidden, isNotFound } from "../lib/page-errors";
import { scaleSchema, type ScaleFormInput, type ScaleFormValues } from "../schemas/scale-schema";
import { RemoveScaleDialog } from "./remove-scale-dialog";
import {
  FixedResponsible,
  ResponsibleField,
  ResponsibleNotAllowed,
  type CurrentResponsible,
} from "./responsible-field";
import { AutoReversalSection } from "./auto-reversal-section";
import { ScaleIdentifier } from "./scale-identifier";

const TRAIL = [{ label: "Balanças", href: SCALES_PATH }] as const;
export const NAME_HELP = "Como a balança aparece nas listas e nos tickets.";
export const CREATED_STATUS = "Balança cadastrada. O identificador está nesta página.";
export const READ_ONLY_TEXT = "Você pode ver estes dados, mas não pode alterá-los.";

const API_ERRORS: ApiErrorOptions<ScaleFormInput> = {
  codes: {
    scale_name_in_use: "name",
    invalid_responsible: "responsible_user_id",
    conflict: "none",
  },
};

const createdScales = new Set<string>();

export function markScaleCreated(id: string): void {
  createdScales.add(id);
}

function ConflictNotice({ message, onRefresh }: { message: string; onRefresh?: () => void }) {
  return (
    <Alert variant="destructive" role="alert">
      <CircleAlert aria-hidden="true" />
      <AlertDescription className="flex flex-col items-start gap-3">
        <p>{message}</p>
        {onRefresh ? (
          <Button type="button" variant="outline" className="text-foreground" onClick={onRefresh}>
            {REFRESH_LABEL}
          </Button>
        ) : null}
      </AlertDescription>
    </Alert>
  );
}

function useViewer() {
  const active = useActiveCompany();
  const me = useMe();
  return {
    id: me.data?.id ?? null,
    name: me.data?.name ?? null,
    eligible: hasPermission(active?.membership, TICKET_READ),
    canReadMembers: hasPermission(active?.membership, "member:read"),
  };
}

function NameField({ form, autoFocus }: { form: ReturnType<typeof useScaleForm>; autoFocus?: boolean }) {
  return (
    <FormField
      control={form.control}
      name="name"
      label="Nome"
      description={NAME_HELP}
      render={({ field, controlProps }) => (
        <Input
          {...controlProps}
          {...field}
          autoFocus={autoFocus}
          autoComplete="off"
          placeholder="Ex.: Balança da matriz"
        />
      )}
    />
  );
}

function useScaleForm(defaults: ScaleFormInput) {
  return useForm<ScaleFormInput, unknown, ScaleFormValues>({
    resolver: zodResolver(scaleSchema),
    mode: "onTouched",
    defaultValues: defaults,
  });
}

function Responsible({
  form,
  current,
}: {
  form: ReturnType<typeof useScaleForm>;
  current: CurrentResponsible | null;
}) {
  const viewer = useViewer();
  const members = useEligibleResponsibles({ enabled: viewer.canReadMembers });
  if (!viewer.canReadMembers) {
    if (current) return <FixedResponsible name={current.name} />;
    return viewer.eligible ? <FixedResponsible name={viewer.name} /> : <ResponsibleNotAllowed />;
  }
  return (
    <ResponsibleField
      control={form.control}
      members={members.data ?? []}
      isLoading={members.isPending}
      isError={members.isError}
      onRetry={() => void members.refetch()}
      meId={viewer.id}
      current={current}
    />
  );
}

function ScaleCreate() {
  const router = useRouter();
  const queryClient = useQueryClient();
  const viewer = useViewer();
  const register = useRegisterScale();
  const [conflict, setConflict] = useState<string | null>(null);
  const form = useScaleForm({ name: "", responsible_user_id: null });
  const defaultResponsible = viewer.eligible ? viewer.id : null;

  useEffect(() => {
    if (!defaultResponsible || form.getValues("responsible_user_id")) return;
    form.reset({ ...form.getValues(), responsible_user_id: defaultResponsible }, { keepDirtyValues: true });
  }, [defaultResponsible, form]);

  const blocked = !viewer.canReadMembers && !viewer.eligible;

  const onSubmit = async (values: ScaleFormValues) => {
    setConflict(null);
    try {
      const scale = await register.mutateAsync(values);
      notify.success("Balança cadastrada.");
      markScaleCreated(scale.id);
      router.push(scaleHref(scale.id));
    } catch (error) {
      if (isApiError(error) && error.code === "conflict") setConflict(error.message);
      if (isApiError(error) && error.code === "invalid_responsible") {
        void queryClient.invalidateQueries({ queryKey: responsibleKeys.all });
      }
      throw error;
    }
  };

  return (
    <div className="mx-auto w-full max-w-2xl">
      <PageHeader title="Nova balança" breadcrumb={<PageBreadcrumb trail={TRAIL} current="Nova balança" />} />
      <Form form={form} onSubmit={onSubmit} apiErrors={API_ERRORS} className="gap-4">
        {conflict ? <ConflictNotice message={conflict} /> : null}
        <NameField form={form} autoFocus />
        <Responsible form={form} current={null} />
        <FormActions
          submitLabel="Cadastrar balança"
          pendingLabel="Cadastrando…"
          submitDisabled={blocked}
          onCancel={() => router.push(SCALES_PATH)}
        />
      </Form>
    </div>
  );
}

function currentOf(scale: Scale): CurrentResponsible {
  return { id: scale.responsible_user_id, name: scale.responsible_name };
}

function ScaleEditForm({ scale }: { scale: Scale }) {
  const router = useRouter();
  const queryClient = useQueryClient();
  const update = useUpdateScale(scale.id);
  const [conflict, setConflict] = useState<string | null>(null);
  const form = useScaleForm({ name: scale.name, responsible_user_id: scale.responsible_user_id });

  const onSubmit = async (values: ScaleFormValues) => {
    setConflict(null);
    const body: UpdateScaleBody = {
      ...(values.name !== scale.name ? { name: values.name } : {}),
      ...(values.responsible_user_id !== scale.responsible_user_id
        ? { responsible_user_id: values.responsible_user_id }
        : {}),
    };
    try {
      await update.mutateAsync(body);
    } catch (error) {
      if (isApiError(error) && error.code === "conflict") setConflict(error.message);
      if (isApiError(error) && error.code === "invalid_responsible") {
        void queryClient.invalidateQueries({ queryKey: responsibleKeys.all });
      }
      throw error;
    }
    notify.success("Alterações salvas.");
    router.push(SCALES_PATH);
  };

  const refresh = async () => {
    const fresh = await queryClient.fetchQuery({ ...scaleQueryOptions(scale.id), staleTime: 0 }).catch(sayReadError);
    if (!fresh) return;
    form.reset({ name: fresh.name, responsible_user_id: fresh.responsible_user_id });
    setConflict(null);
  };

  return (
    <Form form={form} onSubmit={onSubmit} apiErrors={API_ERRORS} className="gap-4">
      {conflict ? <ConflictNotice message={conflict} onRefresh={() => void refresh()} /> : null}
      <NameField form={form} />
      <Responsible form={form} current={currentOf(scale)} />
      <FormActions submitLabel="Salvar" pendingLabel="Salvando…" onCancel={() => router.push(SCALES_PATH)} />
    </Form>
  );
}

function ScaleReadOnly({ scale }: { scale: Scale }) {
  const router = useRouter();
  return (
    <div className="flex flex-col gap-4">
      <Alert variant="info" role="status">
        <Info aria-hidden="true" />
        <AlertDescription>{READ_ONLY_TEXT}</AlertDescription>
      </Alert>
      <LabeledValueList>
        <LabeledValue label="Nome" value={scale.name} />
        <LabeledValue label="Responsável" value={scale.responsible_name ?? EX_MEMBER} />
      </LabeledValueList>
      <div className="flex md:justify-end">
        <Button
          type="button"
          variant="outline"
          className="max-md:w-full"
          onClick={() => router.push(SCALES_PATH)}
        >
          Voltar
        </Button>
      </div>
    </div>
  );
}

function ScaleSkeleton() {
  return (
    <div role="status" aria-busy="true" className="flex flex-col gap-6">
      <span className="sr-only">Carregando…</span>
      {Array.from({ length: 2 }, (_, index) => (
        <div key={index} className="flex flex-col gap-2">
          <Skeleton className="h-4 w-32" />
          <Skeleton className="h-10" />
        </div>
      ))}
      <Skeleton className="h-24" />
    </div>
  );
}

function ScaleEditContent({ id, scale }: { id: string; scale: ReturnType<typeof useScale> }) {
  const router = useRouter();
  const canUpdate = useCan("scale:update");
  const canDelete = useCan("scale:delete");
  const [confirming, setConfirming] = useState(false);

  if (scale.isPending) {
    return (
      <div className="mx-auto w-full max-w-2xl">
        <PageHeader title="Balança" breadcrumb={<PageBreadcrumb trail={TRAIL} current="Balança" />} />
        <ScaleSkeleton />
      </div>
    );
  }
  if (scale.isLoadingError && isForbidden(scale.error)) return <ForbiddenState />;
  if (scale.isLoadingError && isNotFound(scale.error)) return <NotFoundState listName="balanças" listHref={SCALES_PATH} />;
  if (!scale.data) {
    return (
      <div className="mx-auto w-full max-w-2xl">
        <PageHeader title="Balança" breadcrumb={<PageBreadcrumb trail={TRAIL} current="Balança" />} />
        <ErrorAlert message={errorMessage(scale.error)} onRetry={() => void scale.refetch()} />
      </div>
    );
  }

  const data = scale.data;
  const leave = () => router.push(SCALES_PATH);
  return (
    <div className="mx-auto flex w-full max-w-2xl flex-col gap-8">
      <DocumentTitle title={data.name} />
      <div>
        <PageHeader
          title={data.name}
          breadcrumb={<PageBreadcrumb trail={TRAIL} current={data.name} />}
          actions={
            canDelete ? (
              <Button
                type="button"
                variant="outline"
                className="border-destructive text-destructive hover:text-destructive max-sm:w-full"
                onClick={() => setConfirming(true)}
              >
                Remover balança
              </Button>
            ) : null
          }
        />
        {canUpdate ? <ScaleEditForm scale={data} /> : <ScaleReadOnly scale={data} />}
      </div>
      <AutoReversalSection scale={data} onRefresh={() => void scale.refetch()} />
      <ScaleIdentifier id={id} />
      <RemoveScaleDialog
        target={data}
        open={confirming}
        onOpenChange={setConfirming}
        onRemoved={leave}
        onGone={leave}
        onRefresh={() => void scale.refetch()}
      />
    </div>
  );
}

function ScaleEdit({ id }: { id: string }) {
  const scale = useScale(id);
  const [created] = useState(() => createdScales.has(id));
  const loaded = scale.data !== undefined;

  useEffect(() => {
    if (!created || !loaded) return;
    createdScales.delete(id);
    focusPageHeading();
  }, [created, loaded, id]);

  return (
    <>
      <p role="status" className="sr-only">
        {created && loaded ? CREATED_STATUS : ""}
      </p>
      <ScaleEditContent id={id} scale={scale} />
    </>
  );
}

export function ScaleCreatePage() {
  const canCreate = useCan("scale:create");
  return canCreate ? <ScaleCreate /> : <ForbiddenState />;
}

export function ScaleEditPage({ id }: { id: string }) {
  const canRead = useCan("scale:read");
  return canRead ? <ScaleEdit id={id} /> : <ForbiddenState />;
}
