"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useQueryClient } from "@tanstack/react-query";
import { CircleAlert, Info } from "lucide-react";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { useEffect, useState } from "react";
import { useForm, useWatch, type UseFormReturn } from "react-hook-form";

import { DocumentTitle } from "@/components/shared/document-title";
import { ErrorAlert } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { Form } from "@/components/shared/form";
import { FormActions } from "@/components/shared/form-actions";
import { FormField } from "@/components/shared/form-field";
import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { NotFoundState } from "@/components/shared/not-found-state";
import { NumberTextInput } from "@/components/shared/number-text-input";
import { PageBreadcrumb } from "@/components/shared/page-breadcrumb";
import { PageHeader } from "@/components/shared/page-header";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Skeleton } from "@/components/ui/skeleton";
import { Textarea } from "@/components/ui/textarea";
import { useCan } from "@/lib/account/active-company-context";
import { errorMessage, isApiError } from "@/lib/api/api-error";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { notify } from "@/lib/notify";
import { useSearchParam } from "@/lib/use-search-param";

import { useAreas, useRegisterSector, useSector, useUpdateSector, type Sector, type UpdateSectorBody } from "../api/areas";
import { tasksKeys } from "../api/keys";
import { refOf, sameRef } from "../api/people";
import {
  AREAS_PATH,
  LONG_TEXT_MAX,
  REFRESH_LABEL,
  TEXT_MAX,
  auditHref,
  frequencyText,
} from "../lib/labels";
import {
  MAX_CARETAKERS,
  SECTOR_MESSAGES,
  sectorSchema,
  type SectorFormInput,
  type SectorFormValues,
} from "../schemas/sector-schema";
import { ActionsMenu } from "@/components/shared/actions-menu";
import { AreaSelect } from "./area-select";
import { RemoveSectorDialog } from "./area-dialog";
import { ResponsibleCombobox } from "./responsible-combobox";
import { ResponsibleNames } from "./responsible-names";

const TRAIL = [{ label: "Áreas e setores", href: AREAS_PATH }] as const;

export const SECTOR_TEXTS = {
  caretakersHelp: "Até 3 pessoas. Elas recebem por padrão a tarefa que uma observação grave abrir.",
  lookHelp: "O que conferir quando passar por aqui. Aparece na vistoria.",
  frequencyHelp: "1 = todo dia. Se passar esse tempo sem nenhuma observação, o setor aparece em 'Falta visitar'.",
  noAreas: "A companhia ainda não tem áreas. Cadastre as áreas para cadastrar setores.",
  askOwner: "Peça a um dono para cadastrar as áreas.",
  readOnly: "Você pode ver estes dados, mas não pode alterá-los.",
  removed: "Este setor foi removido.",
  areaChanged: "As observações deste setor passam a aparecer na nova área.",
  created: "Setor cadastrado.",
  saved: "Alterações salvas.",
  refreshLists: "Atualizar listas",
};

const API_ERRORS: ApiErrorOptions<SectorFormInput> = {
  codes: { sector_name_in_use: "name", not_found: "none", conflict: "none", forbidden: "none" },
};

type Problem = { message: string; action: "lists" | "refresh" | null };

type SectorForm = UseFormReturn<SectorFormInput, unknown, SectorFormValues>;

function problemOf(error: unknown): Problem | null {
  if (!isApiError(error)) return null;
  if (error.code === "not_found") return { message: error.message, action: "lists" };
  if (error.code === "conflict") return { message: error.message, action: "refresh" };
  if (error.status === 403) return { message: error.message, action: null };
  return null;
}

function ProblemAlert({ problem, onAction }: { problem: Problem; onAction: () => void }) {
  return (
    <Alert variant="destructive" role="alert">
      <CircleAlert aria-hidden="true" />
      <AlertDescription className="flex flex-col items-start gap-3">
        <p>{problem.message}</p>
        {problem.action ? (
          <Button type="button" variant="outline" className="text-foreground" onClick={onAction}>
            {problem.action === "lists" ? SECTOR_TEXTS.refreshLists : REFRESH_LABEL}
          </Button>
        ) : null}
      </AlertDescription>
    </Alert>
  );
}

function SectorFields({
  form,
  current,
  autoFocus,
  noAreas = false,
}: {
  form: SectorForm;
  current: Sector | null;
  autoFocus?: boolean;
  noAreas?: boolean;
}) {
  const areaId = useWatch({ control: form.control, name: "area_id" });
  const areaChanged = current !== null && areaId !== null && areaId !== current.area.id;
  return (
    <>
      <FormField
        control={form.control}
        name="name"
        label="Nome"
        render={({ field, controlProps }) => (
          <Input {...controlProps} {...field} autoFocus={autoFocus} autoComplete="off" maxLength={TEXT_MAX} className="max-md:h-11" />
        )}
      />
      {noAreas ? (
        <NoAreas />
      ) : (
        <FormField
          control={form.control}
          name="area_id"
          label="Área"
          description={areaChanged ? SECTOR_TEXTS.areaChanged : undefined}
          render={({ field, controlProps }) => (
            <AreaSelect
              {...controlProps}
              ref={field.ref}
              value={field.value}
              onChange={field.onChange}
              onBlur={field.onBlur}
              current={current?.area ?? null}
            />
          )}
        />
      )}
      <FormField
        control={form.control}
        name="caretakers"
        label="Responsáveis pelo setor"
        optional
        description={SECTOR_TEXTS.caretakersHelp}
        render={({ field, controlProps }) => (
          <ResponsibleCombobox
            {...controlProps}
            ref={field.ref}
            label="Responsáveis pelo setor"
            value={field.value}
            onChange={(refs) => field.onChange(refs)}
            onBlur={field.onBlur}
            selected={current?.caretakers ?? []}
            max={MAX_CARETAKERS}
            maxMessage={SECTOR_MESSAGES.caretakersMax}
          />
        )}
      />
      <FormField
        control={form.control}
        name="what_to_look_at"
        label="O que olhar"
        optional
        description={SECTOR_TEXTS.lookHelp}
        render={({ field, controlProps }) => (
          <Textarea {...controlProps} {...field} rows={3} maxLength={LONG_TEXT_MAX} className="max-md:text-base" />
        )}
      />
      <FormField
        control={form.control}
        name="frequency_days"
        label="De quantos em quantos dias é vistoriado"
        description={SECTOR_TEXTS.frequencyHelp}
        render={({ field, controlProps }) => (
          <div className="flex items-center gap-2">
            <NumberTextInput
              {...controlProps}
              {...field}
              sanitize={(text) => text}
              inputMode="numeric"
              maxLength={3}
              className="max-w-32 text-right tabular-nums max-md:h-11"
            />
            <span className="text-muted-foreground">
              dia(s)
            </span>
          </div>
        )}
      />
    </>
  );
}

function useSectorForm(defaults: SectorFormInput) {
  return useForm<SectorFormInput, unknown, SectorFormValues>({
    resolver: zodResolver(sectorSchema),
    mode: "onTouched",
    defaultValues: defaults,
  });
}

function useRefreshLists() {
  const queryClient = useQueryClient();
  return () => void queryClient.invalidateQueries({ queryKey: tasksKeys.all });
}

function NoAreas() {
  const canCreate = useCan("sector:create");
  return (
    <Alert variant="info" role="status">
      <Info aria-hidden="true" />
      <AlertDescription className="flex flex-col items-start gap-3">
        <p>{canCreate ? SECTOR_TEXTS.noAreas : `${SECTOR_TEXTS.noAreas} ${SECTOR_TEXTS.askOwner}`}</p>
        {canCreate ? (
          <Button asChild variant="outline" className="text-foreground">
            <Link href={AREAS_PATH}>Cadastrar áreas</Link>
          </Button>
        ) : null}
      </AlertDescription>
    </Alert>
  );
}

function SectorCreate() {
  const router = useRouter();
  const presetArea = useSearchParam("area");
  const areas = useAreas();
  const register = useRegisterSector();
  const refreshLists = useRefreshLists();
  const [problem, setProblem] = useState<Problem | null>(null);
  const form = useSectorForm({
    name: "",
    area_id: presetArea,
    caretakers: [],
    what_to_look_at: "",
    frequency_days: "1",
  });
  const activeAreas = areas.data?.data ?? [];
  const noAreas = areas.data !== undefined && activeAreas.length === 0;
  const single = activeAreas.length === 1 ? activeAreas[0].id : null;

  useEffect(() => {
    if (!single || form.getValues("area_id")) return;
    form.reset({ ...form.getValues(), area_id: single }, { keepDirtyValues: true });
  }, [single, form]);

  const onSubmit = async (values: SectorFormValues) => {
    setProblem(null);
    try {
      await register.mutateAsync(values);
    } catch (error) {
      setProblem(problemOf(error));
      throw error;
    }
    notify.success(SECTOR_TEXTS.created);
    router.push(AREAS_PATH);
  };

  return (
    <div className="mx-auto w-full max-w-2xl">
      <PageHeader title="Novo setor" breadcrumb={<PageBreadcrumb trail={TRAIL} current="Novo setor" />} />
      <Form form={form} onSubmit={onSubmit} apiErrors={API_ERRORS} className="gap-4">
        {problem ? (
          <ProblemAlert
            problem={problem}
            onAction={() => {
              setProblem(null);
              refreshLists();
            }}
          />
        ) : null}
        <SectorFields form={form} current={null} autoFocus noAreas={noAreas} />
        <FormActions
          submitLabel="Cadastrar setor"
          pendingLabel="Cadastrando…"
          submitDisabled={noAreas}
          onCancel={() => router.push(AREAS_PATH)}
        />
      </Form>
    </div>
  );
}

function valuesOf(sector: Sector): SectorFormInput {
  return {
    name: sector.name,
    area_id: sector.area.id,
    caretakers: sector.caretakers.map(refOf),
    what_to_look_at: sector.what_to_look_at ?? "",
    frequency_days: String(sector.frequency_days),
  };
}

export function changedSectorFields(sector: Sector, values: SectorFormValues): UpdateSectorBody {
  const caretakers = sector.caretakers.map(refOf);
  const sameCaretakers =
    caretakers.length === values.caretakers.length && caretakers.every((ref, index) => sameRef(ref, values.caretakers[index]));
  return {
    ...(values.name !== sector.name ? { name: values.name } : {}),
    ...(values.area_id !== sector.area.id ? { area_id: values.area_id } : {}),
    ...(sameCaretakers ? {} : { caretakers: values.caretakers }),
    ...(values.what_to_look_at !== sector.what_to_look_at ? { what_to_look_at: values.what_to_look_at } : {}),
    ...(values.frequency_days !== sector.frequency_days ? { frequency_days: values.frequency_days } : {}),
  };
}

function SectorEditForm({ sector, onRefresh }: { sector: Sector; onRefresh: () => Promise<Sector | undefined> }) {
  const router = useRouter();
  const update = useUpdateSector(sector.id);
  const refreshLists = useRefreshLists();
  const [problem, setProblem] = useState<Problem | null>(null);
  const form = useSectorForm(valuesOf(sector));

  const onSubmit = async (values: SectorFormValues) => {
    setProblem(null);
    const body = changedSectorFields(sector, values);
    try {
      if (Object.keys(body).length > 0) await update.mutateAsync(body);
    } catch (error) {
      setProblem(problemOf(error));
      throw error;
    }
    notify.success(SECTOR_TEXTS.saved);
    router.push(AREAS_PATH);
  };

  const act = async () => {
    const action = problem?.action;
    setProblem(null);
    if (action === "lists") {
      refreshLists();
      return;
    }
    const fresh = await onRefresh();
    if (fresh) form.reset(valuesOf(fresh));
  };

  return (
    <Form form={form} onSubmit={onSubmit} apiErrors={API_ERRORS} className="gap-4">
      {problem ? <ProblemAlert problem={problem} onAction={() => void act()} /> : null}
      <SectorFields form={form} current={sector} />
      <FormActions submitLabel="Salvar" pendingLabel="Salvando…" onCancel={() => router.push(AREAS_PATH)} />
    </Form>
  );
}

function SectorReadOnly({ sector }: { sector: Sector }) {
  const router = useRouter();
  return (
    <div className="flex flex-col gap-4">
      <Alert variant="info" role="status">
        <Info aria-hidden="true" />
        <AlertDescription>{sector.deleted_at ? SECTOR_TEXTS.removed : SECTOR_TEXTS.readOnly}</AlertDescription>
      </Alert>
      <LabeledValueList>
        <LabeledValue label="Nome" value={sector.name} />
        <LabeledValue label="Área" value={sector.area.name} />
        <LabeledValue label="Responsáveis pelo setor" value={sector.caretakers.length > 0 ? <ResponsibleNames people={sector.caretakers} empty="" /> : null} />
        <LabeledValue label="O que olhar" value={sector.what_to_look_at} />
        <LabeledValue label="De quantos em quantos dias é vistoriado" value={frequencyText(sector.frequency_days)} />
      </LabeledValueList>
      <div className="flex md:justify-end">
        <Button type="button" variant="outline" className="max-md:w-full" onClick={() => router.push(AREAS_PATH)}>
          Voltar
        </Button>
      </div>
    </div>
  );
}

function SectorSkeleton() {
  return (
    <div role="status" aria-busy="true" className="flex flex-col gap-6">
      <span className="sr-only">Carregando…</span>
      {Array.from({ length: 4 }, (_, index) => (
        <div key={index} className="flex flex-col gap-2">
          <Skeleton className="h-4 w-32" />
          <Skeleton className="h-10" />
        </div>
      ))}
    </div>
  );
}

function SectorEdit({ id }: { id: string }) {
  const router = useRouter();
  const sector = useSector(id);
  const canUpdate = useCan("sector:update");
  const canDelete = useCan("sector:delete");
  const canSeeHistory = useCan("change_record:read");
  const [confirming, setConfirming] = useState(false);

  if (sector.isPending) {
    return (
      <div className="mx-auto w-full max-w-2xl">
        <PageHeader title="Setor" breadcrumb={<PageBreadcrumb trail={TRAIL} current="Setor" />} />
        <SectorSkeleton />
      </div>
    );
  }
  if (sector.isLoadingError && isApiError(sector.error) && sector.error.status === 404) {
    return <NotFoundState listName="Áreas e setores" listHref={AREAS_PATH} />;
  }
  if (!sector.data) {
    return (
      <div className="mx-auto w-full max-w-2xl">
        <PageHeader title="Setor" breadcrumb={<PageBreadcrumb trail={TRAIL} current="Setor" />} />
        <ErrorAlert message={errorMessage(sector.error)} onRetry={() => void sector.refetch()} />
      </div>
    );
  }

  const data = sector.data;
  const removed = data.deleted_at !== null;
  const entries = [
    ...(canSeeHistory ? [{ kind: "link" as const, label: "Ver histórico", href: auditHref("sector", data.id) }] : []),
    ...(canDelete && !removed ? [{ kind: "destructive" as const, label: "Remover setor", onSelect: () => setConfirming(true) }] : []),
  ];
  return (
    <div className="mx-auto w-full max-w-2xl">
      <DocumentTitle title={data.name} />
      <PageHeader
        title={data.name}
        breadcrumb={<PageBreadcrumb trail={TRAIL} current={data.name} />}
        actions={<ActionsMenu label={`Ações do setor ${data.name}`} entries={entries} />}
      />
      {canUpdate && !removed ? (
        <SectorEditForm
          sector={data}
          onRefresh={async () => {
            const { data: fresh, error } = await sector.refetch();
            if (!error) return fresh;
            notify.error(errorMessage(error));
          }}
        />
      ) : (
        <SectorReadOnly sector={data} />
      )}
      <RemoveSectorDialog
        sector={data}
        open={confirming}
        onOpenChange={setConfirming}
        onRemoved={() => router.push(AREAS_PATH)}
      />
    </div>
  );
}

export function SectorCreatePage() {
  const canCreate = useCan("sector:create");
  return canCreate ? <SectorCreate /> : <ForbiddenState />;
}

export function SectorEditPage({ id }: { id: string }) {
  return <SectorEdit id={id} />;
}
