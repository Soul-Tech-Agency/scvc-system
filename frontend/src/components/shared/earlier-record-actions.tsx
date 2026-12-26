"use client";

import Link from "next/link";
import { createContext, useContext } from "react";
import { useFormState } from "react-hook-form";

import { Button } from "@/components/ui/button";
import { REGISTER_AS_NEW_LABEL, isEarlierRecordError } from "@/lib/api/register-key";

export const RegisteringAsNewContext = createContext<() => void>(() => undefined);

export function EarlierRecordActions({
  href,
  label,
  onRegisterAsNew,
}: {
  href?: string;
  label?: string;
  onRegisterAsNew: () => void;
}) {
  const { errors } = useFormState();
  const registeringAsNew = useContext(RegisteringAsNewContext);
  if (!isEarlierRecordError(errors.root?.api?.type)) return null;
  return (
    <div className="flex flex-wrap gap-2">
      {href ? (
        <Button asChild variant="outline" className="max-md:h-11">
          <Link href={href} target="_blank" rel="noopener">
            {label} <span className="sr-only">(abre em outra aba)</span>
          </Link>
        </Button>
      ) : null}
      <Button
        type="button"
        variant="outline"
        className="max-md:h-11"
        onClick={(event) => {
          onRegisterAsNew();
          registeringAsNew();
          event.currentTarget.form?.requestSubmit();
        }}
      >
        {REGISTER_AS_NEW_LABEL}
      </Button>
    </div>
  );
}
