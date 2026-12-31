import { Fragment } from "react";

import { DateTime, Document, EmptyValue, Money, Phone } from "@/components/shared/formatted-values";
import { formatCalendarDate } from "@/lib/formatters";

import { fieldDisplay, fieldLabelParts, type FieldPath, type RecordName } from "../lib/audit-fields";
import { AnonymizedData } from "./anonymized";
import { OTHER_COMPANY_DATA_TITLE, RestrictedData } from "./restricted";

export function FieldName({ path }: { path: FieldPath }) {
  return (
    <>
      {fieldLabelParts(path).map((part, index) => (
        <Fragment key={index}>
          {index > 0 ? " · " : null}
          {part.known ? part.text : <span className="text-muted-foreground">{part.text}</span>}
        </Fragment>
      ))}
    </>
  );
}

export function FieldValue({ path, value }: { path: FieldPath; value: unknown }) {
  const display = fieldDisplay(path, value);
  switch (display.type) {
    case "empty":
      return <EmptyValue />;
    case "anonymized":
      return <AnonymizedData />;
    case "restricted":
      return <RestrictedData />;
    case "other_company":
      return <RestrictedData title={OTHER_COMPANY_DATA_TITLE} />;
    case "phone":
      return <Phone value={display.value} />;
    case "document":
      return <Document value={display.value} />;
    case "money":
      return <Money value={display.cents} />;
    case "datetime":
      return <DateTime value={display.value} format="seconds" />;
    case "date":
      return <span className="tabular-nums">{formatCalendarDate(display.value)}</span>;
    case "text":
      return <span className="break-words whitespace-pre-wrap">{display.text}</span>;
  }
}

export function RecordNameValue({ name }: { name: RecordName }) {
  switch (name.type) {
    case "anonymized":
      return <AnonymizedData />;
    case "restricted":
      return <RestrictedData />;
    case "name":
      return <>{name.text}</>;
  }
}
