"use client";

import Link from "next/link";
import type { ReactNode } from "react";

import { Money } from "@/components/shared/formatted-values";
import { Button } from "@/components/ui/button";
import { useCan, useIsOwner } from "@/lib/account/active-company-context";
import type { Invoice } from "@/lib/records/invoices";
import { shortText } from "@/lib/short-text";

import { noteImportFields, type NoteDuplicatas } from "../lib/note-import-fields";
import { livePurchaseOf } from "../lib/note-purchase";
import { DuplicatasDialog, createLabel, titleHref, type CategoryPickerProps } from "./duplicatas-dialog";
import { SectionHeading } from "./page-parts";

export const TITLE_LINK_ID = "duplicatas-title-link";

export function useCanCreateTitle(): boolean {
  const isOwner = useIsOwner();
  const canTitle = useCan("title:create");
  const canInvoice = useCan("invoice:read");
  return isOwner || (canTitle && canInvoice);
}

export function duplicatasOf(invoice: Invoice): NoteDuplicatas {
  return invoice.direction === "received" ? noteImportFields(invoice).duplicatas : { state: "none" };
}

export function canCreateFromDuplicatas(invoice: Invoice): boolean {
  const { title, isEntry } = noteImportFields(invoice);
  return (
    duplicatasOf(invoice).state === "read" &&
    title === null &&
    !isEntry &&
    livePurchaseOf(invoice) === null
  );
}

export function DuplicatasSection({
  invoice,
  showAction,
  open,
  onOpenChange,
  renderCategory,
  onChanged,
  onCreated,
}: {
  invoice: Invoice;
  showAction: boolean;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  renderCategory: (props: CategoryPickerProps) => ReactNode;
  onChanged: () => void;
  onCreated: () => void;
}) {
  const duplicatas = duplicatasOf(invoice);
  const generated = noteImportFields(invoice).title;
  const mayCreate = useCanCreateTitle();
  const kind = noteImportFields(invoice).companyRole === "issuer" ? "receivable" : "payable";
  if (duplicatas.state === "none" || duplicatas.state === "not_checked") return null;

  let content: ReactNode;
  if (duplicatas.state === "unreadable") {
    content = <p>As duplicatas desta nota não puderam ser lidas.</p>;
  } else if (generated) {
    const title = generated;
    content =
      title.hidden || !title.id ? (
        <p id={TITLE_LINK_ID} tabIndex={-1} className="outline-none">
          Esta nota gerou uma conta.
        </p>
      ) : (
        <p>
          {"Esta nota gerou a conta "}
          <Link id={TITLE_LINK_ID} href={titleHref(title.kind, title.id)} className="underline">
            {shortText(title.description ?? "ver a conta")}
          </Link>
        </p>
      );
  } else {
    content = (
      <>
        <p className="tabular-nums">
          {duplicatas.count === 1 ? "1 duplicata" : `${duplicatas.count} duplicatas`}
          {" · "}
          <Money value={duplicatas.total} />
        </p>
        {showAction ? (
          <Button type="button" variant="outline" className="self-start max-sm:w-full" onClick={() => onOpenChange(true)}>
            {`${createLabel(kind)} a partir das duplicatas`}
          </Button>
        ) : null}
      </>
    );
  }

  return (
    <section aria-labelledby="duplicatas" className="flex flex-col gap-3">
      <SectionHeading id="duplicatas">Duplicatas</SectionHeading>
      {content}
      {mayCreate && duplicatas.state === "read" && !generated ? (
        <DuplicatasDialog
          invoice={invoice}
          open={open}
          onOpenChange={onOpenChange}
          renderCategory={renderCategory}
          onChanged={onChanged}
          onCreated={onCreated}
        />
      ) : null}
    </section>
  );
}
