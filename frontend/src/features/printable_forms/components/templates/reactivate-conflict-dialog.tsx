"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useQueryClient } from "@tanstack/react-query";
import { CircleAlert } from "lucide-react";
import { useState, type FormEvent } from "react";
import { useForm } from "react-hook-form";

import { CANCEL_LABEL } from "@/components/shared/confirm-dialog";
import { Form } from "@/components/shared/form";
import { FormField } from "@/components/shared/form-field";
import { PendingButton } from "@/components/shared/pending-button";
import { SubmitButton } from "@/components/shared/submit-button";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { errorMessage } from "@/lib/api/api-error";
import { notify } from "@/lib/notify";

import { formsKeys } from "../../api/keys";
import { reactivateTemplate, renameTemplate } from "../../api/templates";
import { templateNameSchema, type TemplateNameInput, type TemplateNameValues } from "../../schemas/template-name";
import { DIALOG_TEXTS } from "../template-dialogs";

export const REACTIVATE_TEXTS = {
  title: "Não foi possível reativar",
  description: (name: string) => `Já existe um modelo ativo com o nome “${name}”. Renomeie um dos dois para reativar.`,
  renameThis: "Renomear este modelo (arquivado)",
  renameActive: "Renomear o modelo ativo",
  step: "Passo 2 de 2",
  back: "Voltar",
  renameAndReactivate: "Renomear e reativar",
  renamedPending: "Renomeado, falta reativar",
  reactivate: "Reativar",
  reactivating: "Reativando…",
  reactivated: "Modelo reativado.",
};

export type ReactivateConflict = { id: string; name: string; conflictingId: string | null };

function RenameStep({
  conflict,
  target,
  pending,
  onPending,
  onBack,
  onRenamed,
  onDone,
}: {
  conflict: ReactivateConflict;
  target: string;
  pending: boolean;
  onPending: (pending: boolean) => void;
  onBack: () => void;
  onRenamed: (error: string) => void;
  onDone: () => void;
}) {
  const form = useForm<TemplateNameInput, unknown, TemplateNameValues>({
    resolver: zodResolver(templateNameSchema()),
    mode: "onTouched",
    defaultValues: { name: "" },
  });
  return (
    <Form
      form={form}
      warnOnLeave={false}
      apiErrors={{ codes: { template_name_in_use: "name" } }}
      className="gap-4"
      onSubmit={async ({ name }) => {
        onPending(true);
        try {
          await renameTemplate(target, name);
          try {
            await reactivateTemplate(conflict.id);
            onDone();
          } catch (error) {
            onRenamed(errorMessage(error));
          }
        } finally {
          onPending(false);
        }
      }}
    >
      <p className="sr-only" role="status">
        {REACTIVATE_TEXTS.step}
      </p>
      <FormField
        control={form.control}
        name="name"
        label={DIALOG_TEXTS.renameLabel}
        description={DIALOG_TEXTS.renameHelper}
        render={({ field, controlProps }) => <Input {...controlProps} {...field} autoFocus autoComplete="off" className="max-sm:h-11" />}
      />
      <DialogFooter>
        <Button type="button" variant="outline" disabled={pending} onClick={onBack}>
          {REACTIVATE_TEXTS.back}
        </Button>
        <SubmitButton pendingLabel={DIALOG_TEXTS.renaming}>
          {REACTIVATE_TEXTS.renameAndReactivate}
        </SubmitButton>
      </DialogFooter>
    </Form>
  );
}

export function ReactivateConflictDialog({ conflict, onClose }: { conflict: ReactivateConflict | null; onClose: () => void }) {
  const queryClient = useQueryClient();
  const [target, setTarget] = useState<string | null>(null);
  const [failure, setFailure] = useState<string | null>(null);
  const [pending, setPending] = useState(false);
  const close = () => {
    setTarget(null);
    setFailure(null);
    void queryClient.invalidateQueries({ queryKey: formsKeys.templates() });
    onClose();
  };
  const done = () => {
    notify.success(REACTIVATE_TEXTS.reactivated);
    close();
  };
  const title = failure ? REACTIVATE_TEXTS.renamedPending : target ? DIALOG_TEXTS.renameTitle : REACTIVATE_TEXTS.title;
  return (
    <Dialog open={conflict !== null} onOpenChange={(open) => !open && !pending && close()}>
      <DialogContent className="sm:max-w-md" onSubmit={(event: FormEvent) => event.stopPropagation()}>
        <DialogHeader>
          <DialogTitle>{title}</DialogTitle>
          <DialogDescription>{conflict && !target ? REACTIVATE_TEXTS.description(conflict.name) : DIALOG_TEXTS.renameDescription}</DialogDescription>
        </DialogHeader>
        {conflict && failure ? (
          <div className="flex flex-col gap-4">
            <Alert variant="destructive" role="alert">
              <CircleAlert aria-hidden="true" />
              <AlertDescription>{failure}</AlertDescription>
            </Alert>
            <DialogFooter>
              <Button type="button" variant="outline" disabled={pending} onClick={close}>
                {CANCEL_LABEL}
              </Button>
              <PendingButton
                type="button"
                pending={pending}
                pendingLabel={REACTIVATE_TEXTS.reactivating}
                onClick={async () => {
                  setPending(true);
                  try {
                    await reactivateTemplate(conflict.id);
                    done();
                  } catch (error) {
                    setFailure(errorMessage(error));
                  } finally {
                    setPending(false);
                  }
                }}
              >
                {REACTIVATE_TEXTS.reactivate}
              </PendingButton>
            </DialogFooter>
          </div>
        ) : conflict && target ? (
          <RenameStep
            conflict={conflict}
            target={target}
            pending={pending}
            onPending={setPending}
            onBack={() => setTarget(null)}
            onRenamed={setFailure}
            onDone={done}
          />
        ) : conflict ? (
          <div className="flex flex-col gap-3">
            <Button type="button" variant="outline" className="h-auto min-h-11 justify-start whitespace-normal" autoFocus onClick={() => setTarget(conflict.id)}>
              {REACTIVATE_TEXTS.renameThis}
            </Button>
            {conflict.conflictingId ? (
              <Button type="button" variant="outline" className="h-auto min-h-11 justify-start whitespace-normal" onClick={() => setTarget(conflict.conflictingId)}>
                {REACTIVATE_TEXTS.renameActive}
              </Button>
            ) : null}
            <DialogFooter>
              <Button type="button" variant="outline" onClick={close}>
                {CANCEL_LABEL}
              </Button>
            </DialogFooter>
          </div>
        ) : null}
      </DialogContent>
    </Dialog>
  );
}
