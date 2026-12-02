"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { ChevronDown, Info, KeyRound, Trash2 } from "lucide-react";
import { useRouter } from "next/navigation";
import { useRef, useState } from "react";
import { useForm } from "react-hook-form";

import { Form } from "@/components/shared/form";
import { FormActions } from "@/components/shared/form-actions";
import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Collapsible, CollapsibleContent, CollapsibleTrigger } from "@/components/ui/collapsible";
import { Separator } from "@/components/ui/separator";
import { isApiError } from "@/lib/api/api-error";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { FORM_ALERT_ERROR } from "@/lib/form-errors";
import { notify } from "@/lib/notify";

import { useCameraAccess } from "../api/access";
import { useUpdateCamera, type Camera } from "../api/cameras";
import { CAMERAS_PATH } from "../lib/paths";
import { cameraFormValues, cameraSchema, updateBodyOf, type CameraInput, type CameraValues } from "../schemas/camera-schema";
import { CameraFields, FIELD_TEXTS } from "./camera-fields";
import { RemoveCameraDialog } from "./remove-camera-dialog";
import { RotateKeyFlow } from "./rotate-key-dialog";
import { CHECKLIST_TEXTS, LgpdReminders, SetupSteps } from "./setup-checklist";

export const CONFIG_TEXTS = {
  data: "Dados da câmera",
  readOnly: "Você pode ver estes dados, mas não pode alterá-los.",
  save: "Salvar",
  saving: "Salvando…",
  saved: "Alterações salvas.",
  refresh: "Atualizar",
  key: "Chave da câmera",
  keyText: "A URL colada na câmera tem uma chave. Ela só aparece quando a câmera é cadastrada ou quando uma nova chave é gerada.",
  rotate: "Gerar nova chave",
  remove: "Remover câmera",
  removeText: "A câmera sai da lista e para de enviar imagens na hora.",
};

const API_ERRORS: ApiErrorOptions<CameraInput> = {
  codes: { camera_name_in_use: "name", conflict: "alert" },
};

type Reload = () => Promise<Camera | undefined>;

function EditForm({ camera, onRefresh, onReload }: { camera: Camera; onRefresh: () => void; onReload: Reload }) {
  const update = useUpdateCamera();
  const form = useForm<CameraInput, unknown, CameraValues>({
    resolver: zodResolver(cameraSchema),
    defaultValues: cameraFormValues(camera),
  });
  const conflict = form.formState.errors.root?.api?.type === "conflict";

  const reloadForm = async () => {
    form.clearErrors(FORM_ALERT_ERROR);
    const fresh = await onReload();
    if (fresh) form.reset(cameraFormValues(fresh));
  };

  const onSubmit = async (values: CameraValues) => {
    const body = updateBodyOf(values, form.formState.defaultValues);
    if (Object.keys(body).length === 0) {
      notify.success(CONFIG_TEXTS.saved);
      form.reset(values);
      return;
    }
    try {
      const saved = await update.mutateAsync({ id: camera.id, body });
      notify.success(CONFIG_TEXTS.saved);
      form.reset(cameraFormValues(saved));
    } catch (error) {
      if (isApiError(error) && error.status === 404) {
        onRefresh();
        return;
      }
      throw error;
    }
  };

  return (
    <Form form={form} onSubmit={onSubmit} apiErrors={API_ERRORS} className="flex max-w-2xl flex-col gap-6">
      {conflict ? (
        <Button
          type="button"
          variant="outline"
          className="self-start"
          onClick={() => void reloadForm()}
        >
          {CONFIG_TEXTS.refresh}
        </Button>
      ) : null}
      <CameraFields control={form.control} />
      <FormActions submitLabel={CONFIG_TEXTS.save} pendingLabel={CONFIG_TEXTS.saving} onCancel={() => form.reset(cameraFormValues(camera))} stickyWhenDirty />
    </Form>
  );
}

function ReadOnlyData({ camera }: { camera: Camera }) {
  return (
    <div className="flex max-w-2xl flex-col gap-4">
      <Alert variant="info">
        <Info aria-hidden="true" />
        <AlertDescription>{CONFIG_TEXTS.readOnly}</AlertDescription>
      </Alert>
      <LabeledValueList>
        <LabeledValue label={FIELD_TEXTS.name} value={camera.name} />
        <LabeledValue label={FIELD_TEXTS.location} value={camera.location} />
      </LabeledValueList>
    </div>
  );
}

function Section({ id, title, children }: { id: string; title: string; children: React.ReactNode }) {
  return (
    <section aria-labelledby={id} className="flex flex-col gap-3">
      <h2 id={id} className="text-lg font-semibold">
        {title}
      </h2>
      {children}
    </section>
  );
}

export function CameraConfigTab({ camera, onRefresh, onReload }: { camera: Camera; onRefresh: () => void; onReload: Reload }) {
  const access = useCameraAccess();
  const router = useRouter();
  const [rotating, setRotating] = useState(false);
  const [removing, setRemoving] = useState(false);
  const rotateButton = useRef<HTMLButtonElement>(null);

  return (
    <div className="flex flex-col gap-6">
      <Section id="camera-data" title={CONFIG_TEXTS.data}>
        {access.update ? <EditForm key={camera.id} camera={camera} onRefresh={onRefresh} onReload={onReload} /> : <ReadOnlyData camera={camera} />}
      </Section>
      <Separator />
      <Section id="camera-key" title={CONFIG_TEXTS.key}>
        <p className="max-w-prose text-sm text-muted-foreground">{CONFIG_TEXTS.keyText}</p>
        {access.update ? (
          <Button ref={rotateButton} type="button" variant="outline" className="self-start max-sm:h-11 max-sm:w-full" onClick={() => setRotating(true)}>
            <KeyRound aria-hidden="true" data-icon="inline-start" />
            {CONFIG_TEXTS.rotate}
          </Button>
        ) : null}
      </Section>
      <Separator />
      <Collapsible className="flex flex-col gap-3">
        <CollapsibleTrigger asChild>
          <Button type="button" variant="ghost" className="group h-auto min-h-11 justify-start px-0 text-left text-base font-semibold whitespace-normal">
            <ChevronDown aria-hidden="true" className="transition-transform group-data-[state=closed]:-rotate-90" />
            {CHECKLIST_TEXTS.heading}
          </Button>
        </CollapsibleTrigger>
        <CollapsibleContent className="flex max-w-prose flex-col gap-4 pl-6">
          <SetupSteps variant="config" />
          <LgpdReminders headingLevel="h3" />
        </CollapsibleContent>
      </Collapsible>
      {access.remove ? (
        <>
          <Separator />
          <Section id="camera-remove" title={CONFIG_TEXTS.remove}>
            <p className="max-w-prose text-sm text-muted-foreground">{CONFIG_TEXTS.removeText}</p>
            <Button
              type="button"
              variant="outline"
              className="self-start border-destructive text-destructive hover:text-destructive max-sm:h-11 max-sm:w-full"
              onClick={() => setRemoving(true)}
            >
              <Trash2 aria-hidden="true" data-icon="inline-start" />
              {CONFIG_TEXTS.remove}
            </Button>
          </Section>
        </>
      ) : null}
      <RotateKeyFlow
        camera={camera}
        open={rotating}
        onOpenChange={setRotating}
        onRemoved={onRefresh}
        onRefresh={onRefresh}
        returnFocus={() => rotateButton.current}
      />
      <RemoveCameraDialog
        camera={camera}
        open={removing}
        onOpenChange={setRemoving}
        onRemoved={() => router.push(CAMERAS_PATH)}
        onRefresh={onRefresh}
      />
    </div>
  );
}
