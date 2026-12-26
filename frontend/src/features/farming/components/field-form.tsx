"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { CircleAlert, Info, Plus } from "lucide-react";
import { useRouter } from "next/navigation";
import { parseAsString, useQueryState } from "nuqs";
import { useEffect, useRef, useState } from "react";
import { useForm } from "react-hook-form";

import { ActionsMenu, type MenuEntry } from "@/components/shared/actions-menu";
import { AreaInput } from "@/components/shared/area-input";
import { ErrorAlert } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { Form } from "@/components/shared/form";
import { FormActions } from "@/components/shared/form-actions";
import { FormField } from "@/components/shared/form-field";
import { Area, DateTime } from "@/components/shared/formatted-values";
import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { NotFoundState } from "@/components/shared/not-found-state";
import { PageBreadcrumb } from "@/components/shared/page-breadcrumb";
import { PageHeader } from "@/components/shared/page-header";
import { TextLink } from "@/components/shared/text-link";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Separator } from "@/components/ui/separator";
import { Skeleton } from "@/components/ui/skeleton";
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { useCan } from "@/lib/account/active-company-context";
import { errorMessage, isApiError } from "@/lib/api/api-error";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { formatCalendarDate } from "@/lib/formatters";
import { notify } from "@/lib/notify";
import { PLANTING_PICKER_PAGE_SIZE, plantingListQueryOptions, type Planting } from "@/lib/records/plantings";
import { useMediaQuery } from "@/lib/use-media-query";

import {
  fieldKeys,
  fieldQueryOptions,
  propertyKeys,
  usePropertyOptions,
  useRegisterField,
  useUpdateField,
  type Field,
} from "../api/fields";
import { REMOVED_HARVEST_LABEL } from "../lib/labels";
import { FARMING_PATHS, historyPath, plantingPath } from "../lib/paths";
import { fieldFormSchema, type FieldFormInput, type FieldFormValues } from "../schemas/field-schemas";
import { FieldRemoveDialog } from "./fields-page";
import { PlantingDialog, cropLine, type PlantingDialogMode } from "@/components/shared/planting-dialog";
import { PlantingRemoveDialog } from "./planting-remove-dialog";
import { PropertyDialog } from "./property-dialog";

export const FIELD_FORM_TEXTS = {
  list: "Talhões",
  newTitle: "Novo talhão",
  create: "Cadastrar talhão",
  another: "Salvar e cadastrar outro",
  created: "Talhão cadastrado.",
  cleared: "Talhão cadastrado. Formulário limpo.",
  saved: "Alterações salvas.",
  noProperty: "Sem propriedade",
  createProperty: "Cadastrar propriedade",
  propertyHelp: "Só use se a fazenda tem mais de uma propriedade.",
  nameHelp: "Como o talhão aparece nas listas. Exemplo: Talhão A.",
  areaNote: "Mudar a área do talhão não muda a área plantada dos plantios que ele já tem.",
  data: "Dados do talhão",
  plantings: "Plantios do talhão",
  plantingsHelp: "O que este talhão tem em cada safra. Os custos e a colheita são de cada plantio.",
  plantingsEmpty: "Este talhão ainda não está em nenhuma safra.",
  addPlanting: "Adicionar plantio",
  readOnly: "Você pode ver estes dados, mas não pode alterá-los.",
  remove: "Remover talhão",
  refreshProperties: "Atualizar propriedades",
  refresh: "Atualizar",
};

const NO_PROPERTY = "none";
const CREATE_PROPERTY = "create";

const API_ERRORS: ApiErrorOptions<FieldFormInput> = {
  fields: { name: "name", area_m2: "area", property_id: "property" },
  codes: { field_name_in_use: "name", not_found: "none", conflict: "none" },
};

function PropertySelect({
  value,
  onChange,
  id,
  ref,
  ...aria
}: {
  value: string | null;
  onChange: (value: string | null) => void;
  id?: string;
  ref?: React.Ref<HTMLButtonElement>;
  "aria-invalid"?: boolean;
  "aria-describedby"?: string;
}) {
  const canCreate = useCan("field:create");
  const properties = usePropertyOptions(true);
  const [creating, setCreating] = useState(false);
  const list = properties.data?.data ?? [];
  return (
    <>
      <Select
        value={value ?? NO_PROPERTY}
        onValueChange={(next) => {
          if (next === CREATE_PROPERTY) setCreating(true);
          else onChange(next === NO_PROPERTY ? null : next);
        }}
      >
        <SelectTrigger id={id} ref={ref} className="w-full max-md:h-11" {...aria}>
          <SelectValue />
        </SelectTrigger>
        <SelectContent>
          <SelectItem value={NO_PROPERTY}>{FIELD_FORM_TEXTS.noProperty}</SelectItem>
          {list.map((property) => (
            <SelectItem key={property.id} value={property.id}>
              {property.name}
            </SelectItem>
          ))}
          {canCreate ? <SelectItem value={CREATE_PROPERTY}>{FIELD_FORM_TEXTS.createProperty}</SelectItem> : null}
        </SelectContent>
      </Select>
      <PropertyDialog
        open={creating}
        onOpenChange={setCreating}
        onSaved={(property) => onChange(property.id)}
      />
    </>
  );
}

function FieldDataForm({ field, onSaved }: { field: Field | null; onSaved: () => void }) {
  const router = useRouter();
  const queryClient = useQueryClient();
  const [propertyParam] = useQueryState("propriedade", parseAsString);
  const register = useRegisterField();
  const update = useUpdateField();
  const another = useRef(false);
  const isDesktop = useMediaQuery("(min-width: 768px)", true);
  const [alert, setAlert] = useState<{ message: string; action: "properties" | "field" } | null>(null);
  const [status, setStatus] = useState("");
  const form = useForm<FieldFormInput, unknown, FieldFormValues>({
    resolver: zodResolver(fieldFormSchema),
    mode: "onTouched",
    defaultValues: {
      property: field ? field.property_id : propertyParam,
      name: field?.name ?? "",
      area: field?.area_m2 ?? null,
    },
  });

  useEffect(() => {
    if (!field) form.setFocus("name");
  }, [field, form]);

  const onSubmit = async (values: FieldFormValues) => {
    setAlert(null);
    setStatus("");
    const again = another.current;
    another.current = false;
    try {
      if (field) {
        await update.mutateAsync({
          id: field.id,
          body: {
            ...(values.name !== field.name ? { name: values.name } : {}),
            ...(values.area_m2 !== field.area_m2 ? { area_m2: values.area_m2 } : {}),
            ...(values.property_id !== field.property_id ? { property_id: values.property_id } : {}),
          },
        });
        notify.success(FIELD_FORM_TEXTS.saved);
        form.reset(form.getValues());
        onSaved();
        return;
      }
      await register.mutateAsync({
        name: values.name,
        area_m2: values.area_m2,
        ...(values.property_id ? { property_id: values.property_id } : {}),
      });
    } catch (error) {
      if (isApiError(error) && error.status === 404 && !error.field) {
        setAlert({ message: error.message, action: "properties" });
      }
      if (isApiError(error) && error.code === "conflict") {
        if (field) setAlert({ message: error.message, action: "field" });
        else notify.error(error.message);
      }
      throw error;
    }
    notify.success(FIELD_FORM_TEXTS.created);
    if (!again) {
      router.push(FARMING_PATHS.fields);
      return;
    }
    form.reset({ property: values.property_id, name: "", area: null });
    setStatus(FIELD_FORM_TEXTS.cleared);
    window.setTimeout(() => form.setFocus("name"), 0);
  };

  const submitAnother = () => {
    another.current = true;
    void form.handleSubmit(onSubmit)();
  };

  const anotherButton = field ? null : (
    <Button type="button" variant={isDesktop ? "secondary" : "outline"} className="max-md:w-full" onClick={submitAnother}>
      {FIELD_FORM_TEXTS.another}
    </Button>
  );

  return (
    <Form form={form} onSubmit={onSubmit} apiErrors={API_ERRORS} className="gap-4">
      <p role="status" className="sr-only">
        {status}
      </p>
      {alert ? (
        <Alert variant="destructive">
          <CircleAlert aria-hidden="true" />
          <AlertDescription className="flex flex-col items-start gap-2">
            <p>{alert.message}</p>
            <Button
              type="button"
              variant="outline"
              className="text-foreground"
              onClick={() => {
                setAlert(null);
                if (alert.action === "properties") {
                  form.setValue("property", null);
                  void queryClient.invalidateQueries({ queryKey: propertyKeys.all });
                } else {
                  void queryClient.invalidateQueries({ queryKey: fieldKeys.all });
                }
              }}
            >
              {alert.action === "properties" ? FIELD_FORM_TEXTS.refreshProperties : FIELD_FORM_TEXTS.refresh}
            </Button>
          </AlertDescription>
        </Alert>
      ) : null}
      <FormField
        control={form.control}
        name="property"
        label="Propriedade"
        optional
        description={FIELD_FORM_TEXTS.propertyHelp}
        render={({ field: control, controlProps }) => (
          <PropertySelect {...controlProps} ref={control.ref} value={control.value} onChange={control.onChange} />
        )}
      />
      <FormField
        control={form.control}
        name="name"
        label="Nome"
        description={FIELD_FORM_TEXTS.nameHelp}
        render={({ field: control, controlProps }) => (
          <Input {...controlProps} {...control} autoComplete="off" maxLength={200} />
        )}
      />
      <FormField
        control={form.control}
        name="area"
        label="Área"
        description={field ? FIELD_FORM_TEXTS.areaNote : undefined}
        render={({ field: control, controlProps }) => (
          <AreaInput
            {...controlProps}
            ref={control.ref}
            name={control.name}
            value={control.value}
            onChange={control.onChange}
            onBlur={control.onBlur}
          />
        )}
      />
      {anotherButton && !isDesktop ? anotherButton : null}
      <FormActions
        submitLabel={field ? "Salvar" : FIELD_FORM_TEXTS.create}
        pendingLabel={field ? "Salvando…" : "Cadastrando…"}
        onCancel={() => router.push(FARMING_PATHS.fields)}
        secondaryAction={isDesktop ? anotherButton : undefined}
      />
    </Form>
  );
}

function PlantingsSection({ field, readOnly }: { field: Field; readOnly: boolean }) {
  const canCreate = useCan("field:create") && !readOnly;
  const canUpdate = useCan("field:update") && !readOnly;
  const canDelete = useCan("field:delete") && !readOnly;
  const canSeeHistory = useCan("change_record:read");
  const isDesktop = useMediaQuery("(min-width: 768px)", true);
  const plantings = useQuery(plantingListQueryOptions({ field_id: field.id, per_page: PLANTING_PICKER_PAGE_SIZE }));
  const [dialog, setDialog] = useState<PlantingDialogMode | null>(null);
  const [removing, setRemoving] = useState<Planting | null>(null);
  const list = plantings.data?.data ?? [];
  const add = () => setDialog({ kind: "from-field", field, takenHarvests: list.map((each) => each.harvest_id) });

  const entries = (planting: Planting): MenuEntry[] => [
    { kind: "link", label: "Ver custos e colheita", href: plantingPath(planting.id) },
    ...(canUpdate
      ? [{ kind: "action" as const, label: "Editar plantio", onSelect: () => setDialog({ kind: "edit", planting, fieldArea: field.area_m2 }) }]
      : []),
    ...(canSeeHistory ? [{ kind: "link" as const, label: "Ver histórico", href: historyPath("planting", planting.id) }] : []),
    ...(canDelete ? [{ kind: "destructive" as const, label: "Remover plantio", onSelect: () => setRemoving(planting) }] : []),
  ];
  const harvestName = (planting: Planting) =>
    planting.harvest_name === null ? (
      <span>{REMOVED_HARVEST_LABEL}</span>
    ) : (
      <TextLink href={plantingPath(planting.id)}>{planting.harvest_name}</TextLink>
    );
  const menu = (planting: Planting) => (
    <ActionsMenu label={`Ações do plantio ${planting.harvest_name ?? REMOVED_HARVEST_LABEL}`} entries={entries(planting)} />
  );

  let body;
  if (plantings.isPending) {
    body = (
      <div className="flex flex-col gap-2">
        <Skeleton className="h-10" />
        <Skeleton className="h-10" />
        <Skeleton className="h-10" />
      </div>
    );
  } else if (plantings.isError) {
    body = <ErrorAlert message={errorMessage(plantings.error)} onRetry={() => void plantings.refetch()} />;
  } else if (list.length === 0) {
    body = (
      <p className="flex flex-wrap items-center gap-x-2 text-sm text-muted-foreground">
        {FIELD_FORM_TEXTS.plantingsEmpty}
        {canCreate ? (
          <Button type="button" variant="link" className="h-auto p-0 max-md:min-h-11" onClick={add}>
            {FIELD_FORM_TEXTS.addPlanting}
          </Button>
        ) : null}
      </p>
    );
  } else if (isDesktop) {
    body = (
      <div className="surface overflow-clip">
        <Table>
          <caption className="sr-only">{`Plantios do talhão ${field.name}`}</caption>
          <TableHeader>
            <TableRow className="hover:bg-transparent">
              <TableHead scope="col" className="bg-muted px-3">Safra</TableHead>
              <TableHead scope="col" className="bg-muted px-3 text-right">Área plantada</TableHead>
              <TableHead scope="col" className="bg-muted px-3 text-right">Plantio em</TableHead>
              <TableHead scope="col" className="bg-muted px-3">Cultivar</TableHead>
              <TableHead scope="col" className="bg-muted px-3">
                <span className="sr-only">Ações</span>
              </TableHead>
            </TableRow>
          </TableHeader>
          <TableBody>
            {list.map((planting) => (
              <TableRow key={planting.id} className="hover:bg-transparent">
                <TableCell className="px-3 whitespace-normal">
                  <span className="flex flex-col">
                    {harvestName(planting)}
                    <span className="text-sm text-muted-foreground">{cropLine(planting)}</span>
                  </span>
                </TableCell>
                <TableCell className="px-3 text-right">
                  <Area m2={planting.planted_area_m2} variant="stacked" abbr />
                </TableCell>
                <TableCell className="px-3 text-right tabular-nums">
                  <DateTime value={planting.planted_on} format="date" emptyText="não informado" />
                </TableCell>
                <TableCell className="px-3 whitespace-normal">{planting.cultivar ?? "—"}</TableCell>
                <TableCell className="px-3 text-right">{menu(planting)}</TableCell>
              </TableRow>
            ))}
          </TableBody>
        </Table>
      </div>
    );
  } else {
    body = (
      <ul aria-label={FIELD_FORM_TEXTS.plantings} className="flex flex-col gap-3">
        {list.map((planting) => (
          <li key={planting.id} className="flex flex-col gap-1 surface p-3 text-sm">
            <div className="flex items-start justify-between gap-3">
              <span className="min-h-11 pt-2.5">{harvestName(planting)}</span>
              {menu(planting)}
            </div>
            <span className="text-muted-foreground">{cropLine(planting)}</span>
            <Area m2={planting.planted_area_m2} variant="stacked" abbr />
            {planting.planted_on || planting.cultivar ? (
              <span>
                {[planting.planted_on ? `Plantio em ${formatCalendarDate(planting.planted_on)}` : null, planting.cultivar]
                  .filter(Boolean)
                  .join(" · ")}
              </span>
            ) : null}
          </li>
        ))}
      </ul>
    );
  }

  return (
    <section aria-labelledby="plantios" className="flex flex-col gap-3">
      <div className="flex flex-col gap-2 sm:flex-row sm:items-start sm:justify-between">
        <div className="flex flex-col gap-1">
          <h2 id="plantios" className="text-lg font-semibold">
            {FIELD_FORM_TEXTS.plantings}
          </h2>
          <p className="text-sm text-muted-foreground">{FIELD_FORM_TEXTS.plantingsHelp}</p>
        </div>
        {canCreate && list.length > 0 ? (
          <Button type="button" variant="outline" className="max-md:w-full" onClick={add}>
            <Plus aria-hidden="true" data-icon="inline-start" />
            {FIELD_FORM_TEXTS.addPlanting}
          </Button>
        ) : null}
      </div>
      {body}
      <PlantingDialog mode={dialog} onClose={() => setDialog(null)} onSaved={() => void plantings.refetch()} />
      <PlantingRemoveDialog planting={removing} onClose={() => setRemoving(null)} onRemoved={() => void plantings.refetch()} />
    </section>
  );
}

function Breadcrumb({ current }: { current: string }) {
  return <PageBreadcrumb trail={[{ label: FIELD_FORM_TEXTS.list, href: FARMING_PATHS.fields }]} current={current} />;
}

function FieldEdit({ id }: { id: string }) {
  const router = useRouter();
  const canUpdate = useCan("field:update");
  const canDelete = useCan("field:delete");
  const field = useQuery(fieldQueryOptions(id));
  const [removing, setRemoving] = useState(false);

  if (field.isPending) {
    return (
      <div className="mx-auto flex w-full max-w-3xl flex-col gap-6">
        <Breadcrumb current={FIELD_FORM_TEXTS.list} />
        <Skeleton className="h-8 w-48" />
        <Skeleton className="h-48" />
        <Skeleton className="h-32" />
      </div>
    );
  }
  if (field.isLoadingError && isApiError(field.error) && field.error.status === 403) return <ForbiddenState />;
  if (field.isLoadingError && isApiError(field.error) && field.error.status === 404) {
    return <NotFoundState listName="talhões" listHref={FARMING_PATHS.fields} />;
  }
  if (!field.data) {
    return (
      <div className="mx-auto w-full max-w-3xl">
        <PageHeader title={FIELD_FORM_TEXTS.list} breadcrumb={<Breadcrumb current={FIELD_FORM_TEXTS.list} />} />
        <ErrorAlert message={errorMessage(field.error)} onRetry={() => void field.refetch()} />
      </div>
    );
  }
  const current = field.data;
  return (
    <div className="mx-auto flex w-full max-w-3xl flex-col gap-6">
      <PageHeader
        className="pb-0"
        title={current.name}
        breadcrumb={<Breadcrumb current={current.name} />}
        actions={
          canDelete ? (
            <Button
              type="button"
              variant="outline"
              className="border-destructive text-destructive hover:text-destructive max-sm:w-full"
              onClick={() => setRemoving(true)}
            >
              {FIELD_FORM_TEXTS.remove}
            </Button>
          ) : null
        }
      />
      <section aria-labelledby="dados" className="flex flex-col gap-3">
        <h2 id="dados" className="text-lg font-semibold">
          {FIELD_FORM_TEXTS.data}
        </h2>
        {canUpdate ? (
          <FieldDataForm key={current.id} field={current} onSaved={() => void field.refetch()} />
        ) : (
          <>
            <Alert variant="info" role="status">
              <Info aria-hidden="true" />
              <AlertDescription>{FIELD_FORM_TEXTS.readOnly}</AlertDescription>
            </Alert>
            <LabeledValueList>
              <LabeledValue label="Propriedade" value={current.property_name ?? FIELD_FORM_TEXTS.noProperty} />
              <LabeledValue label="Nome" value={current.name} />
              <LabeledValue label="Área" value={<Area m2={current.area_m2} abbr />} />
            </LabeledValueList>
          </>
        )}
      </section>
      <Separator />
      <PlantingsSection field={current} readOnly={!canUpdate} />
      <FieldRemoveDialog
        field={removing ? current : null}
        onClose={() => setRemoving(false)}
        onRemoved={() => router.push(FARMING_PATHS.fields)}
      />
    </div>
  );
}

function FieldCreate() {
  return (
    <div className="mx-auto w-full max-w-2xl">
      <PageHeader title={FIELD_FORM_TEXTS.newTitle} breadcrumb={<Breadcrumb current={FIELD_FORM_TEXTS.newTitle} />} />
      <FieldDataForm field={null} onSaved={() => undefined} />
    </div>
  );
}

export function FieldFormPage({ id }: { id?: string }) {
  const canRead = useCan("field:read");
  const canCreate = useCan("field:create");
  if (id) return canRead ? <FieldEdit id={id} /> : <ForbiddenState />;
  return canCreate ? <FieldCreate /> : <ForbiddenState />;
}
