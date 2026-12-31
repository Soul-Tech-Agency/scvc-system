"use client";

import { ChevronDown } from "lucide-react";
import { useState } from "react";
import { useFormContext, useFormState, useWatch } from "react-hook-form";

import { Button } from "@/components/ui/button";
import { Collapsible, CollapsibleContent, CollapsibleTrigger } from "@/components/ui/collapsible";

import { DoubleCountWarning } from "./double-count-warning";
import { PlantingField } from "./planting-field";

const MORE_DETAILS = "Mais detalhes (opcional)";

export function PlantingDetails({ startOpen = false }: { startOpen?: boolean }) {
  const { control, setValue } = useFormContext<{ category: string | null; planting: string | null }>();
  const [opened, setOpened] = useState(startOpen);
  const { errors } = useFormState({ control, name: "planting" });
  const planting = useWatch({ control, name: "planting" });
  const category = useWatch({ control, name: "category" });
  const open = opened || Boolean(errors.planting);
  return (
    <Collapsible open={open} onOpenChange={setOpened}>
      <CollapsibleTrigger asChild>
        <Button type="button" variant="ghost" className="-ml-3" aria-expanded={open}>
          <ChevronDown aria-hidden="true" className={open ? "rotate-180" : undefined} />
          {MORE_DETAILS}
        </Button>
      </CollapsibleTrigger>
      <CollapsibleContent className="flex flex-col gap-4 pt-2">
        <PlantingField
          control={control}
          name="planting"
          value={planting ?? null}
          onCleared={() => setValue("planting", null)}
        />
        {planting ? <DoubleCountWarning categoryId={category ?? null} /> : null}
      </CollapsibleContent>
    </Collapsible>
  );
}
