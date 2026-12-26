"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { Info } from "lucide-react";
import { useEffect, type FormEvent, type ReactNode } from "react";
import { useForm } from "react-hook-form";

import { CANCEL_LABEL } from "@/components/shared/confirm-dialog";
import { Form } from "@/components/shared/form";
import { FormField } from "@/components/shared/form-field";
import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { SubmitButton } from "@/components/shared/submit-button";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { notify } from "@/lib/notify";
import { useReturnFocus } from "@/lib/use-return-focus";

import {
  useRegisterCategory,
  useRenameCategory,
  type Category,
} from "../api/categories";
import { CATEGORY_KINDS, CATEGORY_KIND_LABELS, categoryKindLabel, type CategoryKind } from "../lib/labels";
import {
  categoryCreateSchema,
  categoryRenameSchema,
  type CategoryCreateInput,
  type CategoryCreateValues,
  type CategoryRenameInput,
  type CategoryRenameValues,
} from "../schemas/category-schema";
import { RadioField } from "@/components/shared/radio-field";

export const CATEGORY_DIALOG_TEXTS = {
  createTitle: "Nova categoria",
  createDescription: "Diga para que serve e se é uma despesa ou uma receita.",
  renameDescription: "Só o nome muda. O tipo não pode ser alterado.",
  systemNotice:
    "Esta categoria é usada pelo sistema nas contas que ele gera. Você pode mudar o nome, mas não removê-la.",
  created: "Categoria cadastrada.",
  saved: "Alterações salvas.",
};

export function renameTitle(name: string): string {
  return `Renomear a categoria ${name}`;
}

const CREATE_ERRORS: ApiErrorOptions<CategoryCreateInput> = {
  codes: { category_name_in_use: "name" },
};

const RENAME_ERRORS: ApiErrorOptions<CategoryRenameInput> = {
  codes: { category_name_in_use: "name" },
};

const KIND_OPTIONS = CATEGORY_KINDS.map((kind) => ({ value: kind, label: CATEGORY_KIND_LABELS[kind] }));

function stopOuterSubmit(event: FormEvent) {
  event.stopPropagation();
}

function Footer({
  submitLabel,
  pendingLabel,
  onCancel,
}: {
  submitLabel: string;
  pendingLabel: string;
  onCancel: () => void;
}) {
  return (
    <DialogFooter>
      <Button type="button" variant="outline" onClick={onCancel}>
        {CANCEL_LABEL}
      </Button>
      <SubmitButton pendingLabel={pendingLabel}>{submitLabel}</SubmitButton>
    </DialogFooter>
  );
}

function CreateForm({
  register,
  defaultKind,
  onSaved,
  onCancel,
}: {
  register: ReturnType<typeof useRegisterCategory>;
  defaultKind: CategoryKind | null;
  onSaved: (category: Category) => void;
  onCancel: () => void;
}) {
  const form = useForm<CategoryCreateInput, unknown, CategoryCreateValues>({
    resolver: zodResolver(categoryCreateSchema),
    mode: "onTouched",
    defaultValues: { name: "", kind: defaultKind },
  });

  useEffect(() => {
    form.setFocus("name");
  }, [form]);

  const onSubmit = async (values: CategoryCreateValues) => {
    const category = await register.mutateAsync({ name: values.name, kind: values.kind });
    notify.success(CATEGORY_DIALOG_TEXTS.created);
    onSaved(category);
  };

  return (
    <Form form={form} onSubmit={onSubmit} apiErrors={CREATE_ERRORS} warnOnLeave={false} className="gap-4">
      <FormField
        control={form.control}
        name="name"
        label="Nome"
        render={({ field, controlProps }) => (
          <Input {...controlProps} {...field} autoComplete="off" maxLength={200} />
        )}
      />
      <RadioField
        control={form.control}
        name="kind"
        legend="Tipo"
        options={KIND_OPTIONS}
        className="sm:grid-cols-2"
      />
      <Footer submitLabel="Cadastrar categoria" pendingLabel="Cadastrando…" onCancel={onCancel} />
    </Form>
  );
}

function RenameForm({
  rename,
  category,
  onSaved,
  onCancel,
}: {
  rename: ReturnType<typeof useRenameCategory>;
  category: Category;
  onSaved: (category: Category) => void;
  onCancel: () => void;
}) {
  const form = useForm<CategoryRenameInput, unknown, CategoryRenameValues>({
    resolver: zodResolver(categoryRenameSchema),
    mode: "onTouched",
    defaultValues: { name: category.name },
  });

  useEffect(() => {
    form.setFocus("name");
  }, [form]);

  const onSubmit = async (values: CategoryRenameValues) => {
    const saved =
      values.name === category.name
        ? category
        : await rename.mutateAsync({ id: category.id, name: values.name });
    notify.success(CATEGORY_DIALOG_TEXTS.saved);
    onSaved(saved);
  };

  return (
    <Form form={form} onSubmit={onSubmit} apiErrors={RENAME_ERRORS} warnOnLeave={false} className="gap-4">
      {category.system_key ? (
        <Alert variant="info" role="status">
          <Info aria-hidden="true" />
          <AlertDescription>{CATEGORY_DIALOG_TEXTS.systemNotice}</AlertDescription>
        </Alert>
      ) : null}
      <FormField
        control={form.control}
        name="name"
        label="Nome"
        render={({ field, controlProps }) => (
          <Input {...controlProps} {...field} autoComplete="off" maxLength={200} />
        )}
      />
      <LabeledValueList>
        <LabeledValue label="Tipo" value={categoryKindLabel(category.kind)} />
      </LabeledValueList>
      <Footer submitLabel="Salvar" pendingLabel="Salvando…" onCancel={onCancel} />
    </Form>
  );
}

export type CategoryDialogProps = {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  category?: Category | null;
  defaultKind?: CategoryKind | null;
  companyId?: string;
  onSaved?: (category: Category) => void;
  onCloseAutoFocus?: (event: Event) => void;
};

export function CategoryDialog({
  open,
  onOpenChange,
  category = null,
  defaultKind = null,
  companyId,
  onSaved,
  onCloseAutoFocus,
}: CategoryDialogProps) {
  const register = useRegisterCategory(companyId);
  const rename = useRenameCategory();
  const returnFocus = useReturnFocus(onCloseAutoFocus);
  const pending = register.isPending || rename.isPending;

  const changeOpen = (next: boolean) => {
    if (pending && !next) return;
    onOpenChange(next);
  };

  const close = () => changeOpen(false);

  const saved = (record: Category) => {
    onSaved?.(record);
    onOpenChange(false);
  };

  let body: ReactNode = null;
  if (open) {
    body = category ? (
      <RenameForm rename={rename} category={category} onSaved={saved} onCancel={close} />
    ) : (
      <CreateForm register={register} defaultKind={defaultKind} onSaved={saved} onCancel={close} />
    );
  }

  return (
    <Dialog open={open} onOpenChange={changeOpen}>
      <DialogContent
        className="sm:max-w-md"
        onOpenAutoFocus={returnFocus.onOpenAutoFocus}
        onCloseAutoFocus={returnFocus.onCloseAutoFocus}
        onSubmit={stopOuterSubmit}
      >
        <DialogHeader>
          <DialogTitle>
            {category ? renameTitle(category.name) : CATEGORY_DIALOG_TEXTS.createTitle}
          </DialogTitle>
          <DialogDescription>
            {category ? CATEGORY_DIALOG_TEXTS.renameDescription : CATEGORY_DIALOG_TEXTS.createDescription}
          </DialogDescription>
        </DialogHeader>
        {body}
      </DialogContent>
    </Dialog>
  );
}
