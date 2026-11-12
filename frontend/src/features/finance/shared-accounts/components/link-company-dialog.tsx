"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useForm } from "react-hook-form";

import { CANCEL_LABEL, CLOSE_LABEL } from "@/components/shared/confirm-dialog";
import { Form } from "@/components/shared/form";
import { FormField } from "@/components/shared/form-field";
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
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { COMPANY_KIND_LABEL } from "@/components/shared/company-badges";
import { useActiveCompany } from "@/lib/account/active-company-context";
import { useCompanies, type Company } from "@/lib/account/queries";
import { formatDocument } from "@/lib/formatters";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { useReturnFocus } from "@/lib/use-return-focus";

import { useRegisterLink, type SharingLink } from "../api/shared-accounts";
import { sharingLinkSchema, type SharingLinkInput, type SharingLinkValues } from "../schemas/sharing-link-schema";
import { SHARED_ACCOUNTS_TEXTS } from "../texts";

const API_ERRORS: ApiErrorOptions<SharingLinkInput> = {
  codes: { forbidden: "alert", company_link_exists: "company_id" },
};

function companyLabel(company: Company): string {
  return `${COMPANY_KIND_LABEL[company.kind]} · ${formatDocument(company.document)}`;
}

function LinkForm({
  companies,
  onCancel,
  onLinked,
}: {
  companies: Company[];
  onCancel: () => void;
  onLinked: (link: SharingLink) => void;
}) {
  const register = useRegisterLink();
  const form = useForm<SharingLinkInput, unknown, SharingLinkValues>({
    resolver: zodResolver(sharingLinkSchema),
    defaultValues: { company_id: companies.length === 1 ? (companies[0]?.id ?? null) : null },
  });
  const onSubmit = async (values: SharingLinkValues) => {
    onLinked(await register.mutateAsync(values.company_id));
  };
  return (
    <Form form={form} onSubmit={onSubmit} apiErrors={API_ERRORS} warnOnLeave={false} className="gap-4">
      <FormField
        control={form.control}
        name="company_id"
        label={SHARED_ACCOUNTS_TEXTS.company}
        render={({ field, controlProps }) => (
          <Select value={field.value ?? ""} onValueChange={field.onChange}>
            <SelectTrigger {...controlProps} ref={field.ref} onBlur={field.onBlur} className="w-full max-md:h-11">
              <SelectValue />
            </SelectTrigger>
            <SelectContent position="popper" align="start">
              {companies.map((company) => (
                <SelectItem key={company.id} value={company.id} textValue={company.name}>
                  <span className="flex flex-col items-start">
                    <span>{company.name}</span>
                    <span className="text-muted-foreground">{companyLabel(company)}</span>
                  </span>
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
        )}
      />
      <p className="text-sm text-muted-foreground">{SHARED_ACCOUNTS_TEXTS.dialogHelp}</p>
      <DialogFooter>
        <Button type="button" variant="outline" className="max-sm:h-11" onClick={onCancel}>
          {CANCEL_LABEL}
        </Button>
        <SubmitButton pendingLabel={SHARED_ACCOUNTS_TEXTS.submitPending} className="max-sm:h-11">
          {SHARED_ACCOUNTS_TEXTS.submit}
        </SubmitButton>
      </DialogFooter>
    </Form>
  );
}

function LinkBody({ onCancel, onLinked }: { onCancel: () => void; onLinked: (link: SharingLink) => void }) {
  const active = useActiveCompany();
  const companies = useCompanies();
  const owned = (companies.data ?? []).filter(
    (company) => company.membership?.role === "owner" && !company.deleted_at && company.id !== active?.company.id,
  );
  if (companies.isPending) return <p role="status">Carregando…</p>;
  if (owned.length === 0) {
    return (
      <>
        <Alert variant="info" role="note">
          <AlertDescription>{SHARED_ACCOUNTS_TEXTS.noOtherCompany}</AlertDescription>
        </Alert>
        <DialogFooter>
          <Button type="button" variant="outline" className="max-sm:h-11" onClick={onCancel}>
            {CLOSE_LABEL}
          </Button>
        </DialogFooter>
      </>
    );
  }
  return <LinkForm companies={owned} onCancel={onCancel} onLinked={onLinked} />;
}

export function LinkCompanyDialog({
  open,
  onOpenChange,
  onLinked,
  onCloseAutoFocus,
}: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onLinked: (link: SharingLink) => void;
  onCloseAutoFocus?: (event: Event) => void;
}) {
  const returnFocus = useReturnFocus(onCloseAutoFocus);
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent onOpenAutoFocus={returnFocus.onOpenAutoFocus} onCloseAutoFocus={returnFocus.onCloseAutoFocus}>
        <DialogHeader>
          <DialogTitle>{SHARED_ACCOUNTS_TEXTS.link}</DialogTitle>
          <DialogDescription>{SHARED_ACCOUNTS_TEXTS.dialogDescription}</DialogDescription>
        </DialogHeader>
        <LinkBody onCancel={() => onOpenChange(false)} onLinked={onLinked} />
      </DialogContent>
    </Dialog>
  );
}
