"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useRouter } from "next/navigation";
import { useEffect, type FormEvent, type ReactNode } from "react";
import { useForm } from "react-hook-form";

import { CANCEL_LABEL, ConfirmDialog } from "@/components/shared/confirm-dialog";
import { Form } from "@/components/shared/form";
import { FormField } from "@/components/shared/form-field";
import { SubmitButton } from "@/components/shared/submit-button";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { notify } from "@/lib/notify";
import { useReturnFocus } from "@/lib/use-return-focus";

import {
  deleteTemplate,
  discardDraft,
  useCopyTemplate,
  useCreateTemplate,
  useRenameTemplate,
  useTemplateAction,
} from "../api/templates";
import type { Template, TemplateSummary } from "../api/types";
import { editorHref } from "../lib/paths";
import { templateNameSchema, type TemplateNameInput, type TemplateNameValues } from "../schemas/template-name";

export const DIALOG_TEXTS = {
  newTitle: "Novo modelo",
  newDescription: "Dê um nome para o modelo. Você escreve o texto do documento na próxima tela.",
  nameLabel: "Nome do modelo",
  newHelper: "Este nome é o do modelo na lista. O título do documento é o que você escrever no texto.",
  create: "Criar modelo",
  creating: "Criando…",
  copyTitle: "Copiar modelo",
  copyDescription: (name: string) => `Cria um modelo novo com o mesmo texto de “${name}”. A numeração começa em Nº 0001.`,
  copyLabel: "Nome da cópia",
  copyDefault: (name: string) => `${name} (cópia)`,
  copy: "Copiar modelo",
  copying: "Copiando…",
  copied: "Modelo copiado.",
  renameTitle: "Renomear modelo",
  renameDescription: "Muda o nome do modelo na lista.",
  renameLabel: "Novo nome",
  renameHelper: "Os documentos já emitidos mantêm o nome com que foram impressos.",
  rename: "Renomear",
  renaming: "Renomeando…",
  renamed: "Modelo renomeado.",
  archiveTitle: (name: string) => `Arquivar o modelo ${name}?`,
  archiveBody: "Ele sai da lista de modelos para emitir. Os documentos já emitidos continuam na lista e podem ser reimpressos.",
  archive: "Arquivar",
  archiving: "Arquivando…",
  archived: "Modelo arquivado.",
  discardTitle: (number: number) => `Descartar o rascunho da versão ${number}?`,
  discardBody: (number: number) =>
    `A versão ${number - 1} publicada continua a mesma. O que você mudou no rascunho será perdido. Esta ação não pode ser desfeita.`,
  discard: "Descartar",
  discarding: "Descartando…",
  discarded: "Rascunho descartado.",
  deleteTitle: (name: string) => `Excluir o modelo ${name}?`,
  deleteBody: "O modelo e o rascunho saem do sistema. Esta ação não pode ser desfeita.",
  delete: "Excluir",
  deleting: "Excluindo…",
  deleted: "Modelo excluído.",
};

const NAME_ERRORS: ApiErrorOptions<TemplateNameInput> = { codes: { template_name_in_use: "name" } };

function NameForm({
  label,
  helper,
  defaultName,
  submitLabel,
  pendingLabel,
  onSubmit,
  onCancel,
}: {
  label: string;
  helper?: string;
  defaultName: string;
  submitLabel: string;
  pendingLabel: string;
  onSubmit: (name: string) => Promise<unknown>;
  onCancel: () => void;
}) {
  const form = useForm<TemplateNameInput, unknown, TemplateNameValues>({
    resolver: zodResolver(templateNameSchema()),
    mode: "onTouched",
    defaultValues: { name: defaultName },
  });

  useEffect(() => {
    form.setFocus("name", { shouldSelect: defaultName !== "" });
    if (defaultName !== "") void form.trigger("name");
  }, [form, defaultName]);

  return (
    <Form form={form} onSubmit={({ name }) => onSubmit(name)} apiErrors={NAME_ERRORS} warnOnLeave={false} className="gap-4">
      <FormField
        control={form.control}
        name="name"
        label={label}
        description={helper}
        render={({ field, controlProps }) => <Input {...controlProps} {...field} autoComplete="off" className="max-sm:h-11" />}
      />
      <DialogFooter>
        <Button type="button" variant="outline" onClick={onCancel} className="max-sm:h-11">
          {CANCEL_LABEL}
        </Button>
        <SubmitButton pendingLabel={pendingLabel} className="max-sm:h-11">
          {submitLabel}
        </SubmitButton>
      </DialogFooter>
    </Form>
  );
}

function NameDialog({
  open,
  onOpenChange,
  title,
  description,
  children,
}: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  title: string;
  description: string;
  children: ReactNode;
}) {
  const returnFocus = useReturnFocus();
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent
        className="sm:max-w-md"
        onOpenAutoFocus={returnFocus.onOpenAutoFocus}
        onCloseAutoFocus={returnFocus.onCloseAutoFocus}
        onSubmit={(event: FormEvent) => event.stopPropagation()}
      >
        <DialogHeader>
          <DialogTitle>{title}</DialogTitle>
          <DialogDescription>{description}</DialogDescription>
        </DialogHeader>
        {open ? children : null}
      </DialogContent>
    </Dialog>
  );
}

type OpenProps = { open: boolean; onOpenChange: (open: boolean) => void };

export function NewTemplateDialog({ open, onOpenChange }: OpenProps) {
  const create = useCreateTemplate();
  const router = useRouter();
  return (
    <NameDialog open={open} onOpenChange={onOpenChange} title={DIALOG_TEXTS.newTitle} description={DIALOG_TEXTS.newDescription}>
      <NameForm
        label={DIALOG_TEXTS.nameLabel}
        helper={DIALOG_TEXTS.newHelper}
        defaultName=""
        submitLabel={DIALOG_TEXTS.create}
        pendingLabel={DIALOG_TEXTS.creating}
        onCancel={() => onOpenChange(false)}
        onSubmit={async (name) => {
          const created = await create.mutateAsync(name);
          onOpenChange(false);
          router.push(editorHref(created.id));
        }}
      />
    </NameDialog>
  );
}

export function CopyTemplateDialog({ template, ...props }: OpenProps & { template: Pick<TemplateSummary, "id" | "name"> }) {
  const copy = useCopyTemplate();
  const router = useRouter();
  return (
    <NameDialog {...props} title={DIALOG_TEXTS.copyTitle} description={DIALOG_TEXTS.copyDescription(template.name)}>
      <NameForm
        label={DIALOG_TEXTS.copyLabel}
        defaultName={DIALOG_TEXTS.copyDefault(template.name)}
        submitLabel={DIALOG_TEXTS.copy}
        pendingLabel={DIALOG_TEXTS.copying}
        onCancel={() => props.onOpenChange(false)}
        onSubmit={async (name) => {
          const created = await copy.mutateAsync({ id: template.id, name });
          notify.success(DIALOG_TEXTS.copied);
          props.onOpenChange(false);
          router.push(editorHref(created.id));
        }}
      />
    </NameDialog>
  );
}

export function RenameTemplateDialog({
  template,
  onRenamed,
  ...props
}: OpenProps & { template: Pick<TemplateSummary, "id" | "name">; onRenamed?: (template: Template) => void }) {
  const rename = useRenameTemplate();
  return (
    <NameDialog {...props} title={DIALOG_TEXTS.renameTitle} description={DIALOG_TEXTS.renameDescription}>
      <NameForm
        label={DIALOG_TEXTS.renameLabel}
        helper={DIALOG_TEXTS.renameHelper}
        defaultName={template.name}
        submitLabel={DIALOG_TEXTS.rename}
        pendingLabel={DIALOG_TEXTS.renaming}
        onCancel={() => props.onOpenChange(false)}
        onSubmit={async (name) => {
          if (name === template.name) {
            props.onOpenChange(false);
            return;
          }
          const renamed = await rename.mutateAsync({ id: template.id, name });
          notify.success(DIALOG_TEXTS.renamed);
          props.onOpenChange(false);
          onRenamed?.(renamed);
        }}
      />
    </NameDialog>
  );
}

export function DiscardDraftDialog({
  template,
  draftNumber,
  onDone,
  ...props
}: OpenProps & { template: Pick<TemplateSummary, "id">; draftNumber: number; onDone?: () => void }) {
  const discard = useTemplateAction(discardDraft);
  return (
    <ConfirmDialog
      {...props}
      variant="default"
      title={DIALOG_TEXTS.discardTitle(draftNumber)}
      description={DIALOG_TEXTS.discardBody(draftNumber)}
      confirmLabel={DIALOG_TEXTS.discard}
      pendingLabel={DIALOG_TEXTS.discarding}
      onConfirm={async () => {
        await discard.mutateAsync(template.id);
        notify.success(DIALOG_TEXTS.discarded);
        onDone?.();
      }}
    />
  );
}

export function DeleteTemplateDialog({
  template,
  onDone,
  ...props
}: OpenProps & { template: Pick<TemplateSummary, "id" | "name">; onDone?: () => void }) {
  const remove = useTemplateAction(deleteTemplate);
  return (
    <ConfirmDialog
      {...props}
      variant="destructive"
      title={DIALOG_TEXTS.deleteTitle(template.name)}
      description={DIALOG_TEXTS.deleteBody}
      confirmLabel={DIALOG_TEXTS.delete}
      pendingLabel={DIALOG_TEXTS.deleting}
      codes={["invalid"]}
      onConfirm={async () => {
        await remove.mutateAsync(template.id);
        notify.success(DIALOG_TEXTS.deleted);
        onDone?.();
      }}
    />
  );
}
