"use client";

import { CircleAlert, Info } from "lucide-react";
import Link from "next/link";
import { useEffect, useState } from "react";
import { useFormContext, useWatch } from "react-hook-form";

import { FormField } from "@/components/shared/form-field";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import { useCan, useIsOwner } from "@/lib/account/active-company-context";

import { useAreas } from "../api/areas";
import { AREAS_PATH } from "../lib/labels";
import { AreaSelect, SectorSelect } from "./area-select";

type Place = { id: string; name: string } | null;

export function TopAlert({ message, action }: { message: string; action?: { label: string; onClick: () => void } }) {
  return (
    <Alert variant="destructive" role="alert">
      <CircleAlert aria-hidden="true" />
      <AlertDescription className="flex flex-col items-start gap-3">
        <p>{message}</p>
        {action ? (
          <Button type="button" variant="outline" className="text-foreground" onClick={action.onClick}>
            {action.label}
          </Button>
        ) : null}
      </AlertDescription>
    </Alert>
  );
}

function NoAreas({ text }: { text: string }) {
  const canCreate = useCan("sector:create");
  const owner = useIsOwner();
  return (
    <Alert variant="info" role="status">
      <Info aria-hidden="true" />
      <AlertDescription className="flex flex-col items-start gap-3">
        <p>{text}</p>
        {canCreate || owner ? (
          <Button asChild variant="outline" className="text-foreground">
            <Link href={AREAS_PATH}>Cadastrar áreas</Link>
          </Button>
        ) : (
          <p>Peça a um dono para cadastrar as áreas.</p>
        )}
      </AlertDescription>
    </Alert>
  );
}

export function AreaAndSectorFields({
  current,
  noAreasText,
}: {
  current: { area: Place; sector: Place } | null;
  noAreasText: string;
}) {
  const form = useFormContext<{ area_id: string | null; sector_id: string | null }>();
  const areas = useAreas();
  const [cleared, setCleared] = useState("");
  const areaId = useWatch({ control: form.control, name: "area_id" });
  const creating = current === null;
  const noAreas = creating && areas.data !== undefined && areas.data.data.length === 0;
  const onlyArea = creating && areas.data?.data.length === 1 ? areas.data.data[0].id : null;

  useEffect(() => {
    if (onlyArea && form.getValues("area_id") === null) form.setValue("area_id", onlyArea);
  }, [onlyArea, form]);

  return (
    <>
      <div className="grid gap-4 md:grid-cols-2">
        {noAreas ? (
          <NoAreas text={noAreasText} />
        ) : (
          <FormField
            control={form.control}
            name="area_id"
            label="Área"
            optional={current !== null && current.area === null}
            render={({ field, controlProps }) => (
              <AreaSelect
                {...controlProps}
                ref={field.ref}
                value={field.value}
                current={current?.area ?? null}
                onBlur={field.onBlur}
                onChange={(next) => {
                  field.onChange(next);
                  if (next !== field.value && form.getValues("sector_id") !== null) {
                    form.setValue("sector_id", null, { shouldDirty: true });
                    setCleared("O setor foi limpo.");
                  }
                }}
              />
            )}
          />
        )}
        <FormField
          control={form.control}
          name="sector_id"
          label="Setor"
          optional
          description={areaId ? undefined : "Escolha a área primeiro."}
          render={({ field, controlProps }) => (
            <SectorSelect
              {...controlProps}
              ref={field.ref}
              areaId={areaId}
              value={field.value}
              current={current?.sector ?? null}
              onBlur={field.onBlur}
              onChange={(next) => {
                setCleared("");
                field.onChange(next);
              }}
            />
          )}
        />
      </div>
      <p role="status" aria-live="polite" className="sr-only">
        {cleared}
      </p>
    </>
  );
}

export function FormSkeleton() {
  return (
    <div role="status" aria-busy="true" className="flex flex-col gap-4">
      <span className="sr-only">Carregando…</span>
      <Skeleton className="h-6 w-40" />
      <Skeleton className="h-10" />
      <Skeleton className="h-10" />
      <Skeleton className="h-20" />
      <Skeleton className="h-6 w-40" />
      <Skeleton className="h-10" />
    </div>
  );
}
