"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useRouter } from "next/navigation";
import { useState } from "react";
import { useForm } from "react-hook-form";

import { ForbiddenState } from "@/components/shared/forbidden-state";
import { Form } from "@/components/shared/form";
import { FormActions } from "@/components/shared/form-actions";
import { PageBreadcrumb } from "@/components/shared/page-breadcrumb";
import { PageHeader } from "@/components/shared/page-header";
import { Button } from "@/components/ui/button";
import { isApiError } from "@/lib/api/api-error";
import { FORM_ALERT_ERROR, type ApiErrorOptions } from "@/lib/form-errors";
import { notify } from "@/lib/notify";

import { useCameraAccess } from "../api/access";
import { useRegisterCamera, type PublishUrls } from "../api/cameras";
import { CAMERAS_PATH, cameraHref } from "../lib/paths";
import { cameraSchema, EMPTY_CAMERA, registerInputOf, type CameraInput, type CameraValues } from "../schemas/camera-schema";
import { CameraFields } from "./camera-fields";
import { CamerasUnavailableState } from "./cameras-unavailable-state";
import { PublishUrlDialog, type PublishReveal } from "./publish-url-dialog";

export const REGISTER_TEXTS = {
  cameras: "Câmeras",
  title: "Cadastrar câmera",
  description: "Depois de cadastrar, o sistema mostra a URL para colar no painel da câmera.",
  submit: "Cadastrar câmera",
  pending: "Cadastrando câmera…",
  registered: "Câmera cadastrada.",
  retry: "Tentar de novo",
};

const API_ERRORS: ApiErrorOptions<CameraInput> = {
  codes: { camera_name_in_use: "name", conflict: "alert" },
};

function RegisterForm({ onUnavailable }: { onUnavailable: () => void }) {
  const router = useRouter();
  const register = useRegisterCamera();
  const [reveal, setReveal] = useState<PublishReveal | null>(null);
  const [done, setDone] = useState<string | null>(null);
  const form = useForm<CameraInput, unknown, CameraValues>({
    resolver: zodResolver(cameraSchema),
    defaultValues: EMPTY_CAMERA,
  });
  const conflict = form.formState.errors.root?.api?.type === "conflict";

  const onSubmit = async (values: CameraValues) => {
    const revealed: { publish: PublishUrls | null } = { publish: null };
    try {
      const camera = await register.mutateAsync({
        input: registerInputOf(values),
        reveal: (publish) => {
          revealed.publish = publish;
        },
      });
      const { publish } = revealed;
      revealed.publish = null;
      if (publish) setReveal({ kind: "register", camera: { id: camera.id, name: camera.name, location: camera.location }, publish });
    } catch (error) {
      if (isApiError(error) && error.status === 404) {
        onUnavailable();
        return;
      }
      throw error;
    }
  };

  return (
    <>
      <Form form={form} onSubmit={onSubmit} apiErrors={API_ERRORS} warnOnLeave={reveal === null && done === null} className="flex max-w-2xl flex-col gap-6">
        <fieldset disabled={reveal !== null || done !== null} className="flex flex-col gap-6">
          {conflict ? (
            <Button
              type="submit"
              variant="outline"
              className="self-start"
              onClick={() => form.clearErrors(FORM_ALERT_ERROR)}
            >
              {REGISTER_TEXTS.retry}
            </Button>
          ) : null}
          <CameraFields control={form.control} autoFocus />
          <FormActions submitLabel={REGISTER_TEXTS.submit} pendingLabel={REGISTER_TEXTS.pending} onCancel={() => router.push(CAMERAS_PATH)} />
        </fieldset>
      </Form>
      <PublishUrlDialog
        reveal={reveal}
        onDone={() => {
          if (!reveal) return;
          setDone(reveal.camera.id);
          setReveal(null);
          notify.success(REGISTER_TEXTS.registered);
          router.push(cameraHref(reveal.camera.id));
        }}
        onCloseAutoFocus={(event) => event.preventDefault()}
      />
    </>
  );
}

export function CameraRegisterPage() {
  const access = useCameraAccess();
  const [unavailable, setUnavailable] = useState(false);
  if (!access.create) return <ForbiddenState />;
  if (unavailable) return <CamerasUnavailableState />;
  return (
    <div className="flex flex-col">
      <PageHeader
        title={REGISTER_TEXTS.title}
        description={REGISTER_TEXTS.description}
        breadcrumb={<PageBreadcrumb trail={[{ label: REGISTER_TEXTS.cameras, href: CAMERAS_PATH }]} current={REGISTER_TEXTS.title} />}
      />
      <RegisterForm onUnavailable={() => setUnavailable(true)} />
    </div>
  );
}
