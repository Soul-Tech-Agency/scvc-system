"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useQueryClient } from "@tanstack/react-query";
import { useState, type ReactNode } from "react";
import { useForm } from "react-hook-form";

import { ErrorAlert } from "@/components/shared/error-state";
import { Form } from "@/components/shared/form";
import { FormField } from "@/components/shared/form-field";
import { Button } from "@/components/ui/button";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { ApiError, errorMessage, isApiError } from "@/lib/api/api-error";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { notify } from "@/lib/notify";

import { financeSettingsKeys } from "../api/keys";
import type { FinanceSettings } from "../api/settings";
import {
  shareholderKeys,
  useSetShareholderFarm,
  useShareholderFarms,
  type ShareholderFarm,
} from "../api/shareholder-positions";
import {
  SHAREHOLDER_FARMS_SECTION_ID,
  SHAREHOLDER_FARMS_TEXTS,
  byCpfOptionText,
  farmOwnerTexts,
} from "../lib/shareholder-texts";
import {
  BY_CPF,
  farmOwnerSchema,
  type FarmOwnerFormInput,
  type FarmOwnerFormValues,
} from "../schemas/shareholder-schemas";
import { Footer, FormDialog } from "./card-entry-dialogs";
import { BlocksSkeleton } from "./detail-parts";
import { SETTINGS_SECTION_TEXTS, SectionHeading } from "./settings-sections";

type Shareholders = FinanceSettings["shareholders"];

const t = SHAREHOLDER_FARMS_TEXTS;

const API_ERRORS: ApiErrorOptions<FarmOwnerFormInput> = {
  codes: { conflict: "alert", forbidden: "alert", not_a_shareholder: "partner", network: "alert" },
};

function FarmOwnerForm({
  farm,
  shareholders,
  save,
  onChanged,
  onClose,
}: {
  farm: ShareholderFarm;
  shareholders: Shareholders;
  save: ReturnType<typeof useSetShareholderFarm>;
  onChanged: (farm: ShareholderFarm) => void;
  onClose: () => void;
}) {
  const queryClient = useQueryClient();
  const form = useForm<FarmOwnerFormInput, unknown, FarmOwnerFormValues>({
    resolver: zodResolver(farmOwnerSchema),
    mode: "onTouched",
    defaultValues: { partner: farm.choice?.in_force ? farm.choice.partner_id : BY_CPF },
  });

  const onSubmit = async ({ partner }: FarmOwnerFormValues) => {
    try {
      await save.mutateAsync({
        farm_company_id: farm.farm_company_id,
        partner_id: partner,
        current_partner_id: farm.choice?.partner_id ?? null,
      });
    } catch (error) {
      const now = queryClient
        .getQueryData<ShareholderFarm[]>(shareholderKeys.farms())
        ?.find((each) => each.farm_company_id === farm.farm_company_id);
      if (isApiError(error) && error.code === "not_a_shareholder") {
        void queryClient.invalidateQueries({ queryKey: financeSettingsKeys.all });
        form.setValue("partner", "");
        if (now?.choice?.partner_id === partner) onChanged(now);
      }
      if (isApiError(error) && error.code === "conflict") {
        if (now) onChanged(now);
        throw new ApiError({ status: error.status, code: error.code, message: t.changed });
      }
      throw error;
    }
    notify.success(SETTINGS_SECTION_TEXTS.saved);
    onClose();
  };

  return (
    <Form form={form} onSubmit={onSubmit} apiErrors={API_ERRORS} warnOnLeave={false} className="gap-4">
      <FormField
        control={form.control}
        name="partner"
        label={t.partner}
        note={t.effect}
        render={({ field, controlProps }) => (
          <Select value={field.value} onValueChange={field.onChange}>
            <SelectTrigger {...controlProps} ref={field.ref} onBlur={field.onBlur} className="w-full max-md:h-11">
              <SelectValue placeholder={t.placeholder} />
            </SelectTrigger>
            <SelectContent position="popper" align="start">
              <SelectItem value={BY_CPF}>{byCpfOptionText(farm)}</SelectItem>
              {shareholders.map((each) =>
                each.partner_name ? (
                  <SelectItem key={each.partner_id} value={each.partner_id}>
                    {each.partner_name}
                  </SelectItem>
                ) : null,
              )}
            </SelectContent>
          </Select>
        )}
      />
      <Footer onCancel={onClose} submit={t.save} pending={t.saving} />
    </Form>
  );
}

export function ShareholderFarmsSection({ shareholders }: { shareholders: Shareholders }) {
  const farms = useShareholderFarms();
  const save = useSetShareholderFarm();
  const [farm, setFarm] = useState<ShareholderFarm | null>(null);
  const [open, setOpen] = useState(false);

  let content: ReactNode;
  if (farms.isPending) {
    content = <BlocksSkeleton blocks={1} />;
  } else if (!farms.data) {
    content = <ErrorAlert message={errorMessage(farms.error)} onRetry={() => void farms.refetch()} />;
  } else if (farms.data.length === 0) {
    content = <p className="text-sm text-muted-foreground">{t.empty}</p>;
  } else {
    content = (
      <ul className="flex flex-col divide-y surface">
        {farms.data.map((each) => (
          <li key={each.farm_company_id} className="flex flex-wrap items-center justify-between gap-2 px-3 py-2">
            <div className="flex min-w-0 flex-1 basis-56 flex-col gap-1 wrap-anywhere">
              <span>{each.farm_name}</span>
              {farmOwnerTexts(each).map((text) => (
                <span key={text} className="text-sm text-muted-foreground">
                  {text}
                </span>
              ))}
            </div>
            <Button
              type="button"
              variant="outline"
              size="sm"
              className="max-md:h-11"
              aria-label={`${t.choose} de ${each.farm_name}`}
              onClick={() => {
                setFarm(each);
                setOpen(true);
              }}
            >
              {t.choose}
            </Button>
          </li>
        ))}
      </ul>
    );
  }

  return (
    <section className="flex flex-col gap-3">
      <SectionHeading id={SHAREHOLDER_FARMS_SECTION_ID} title={t.title} sentence={t.sentence} />
      {content}
      {farm ? (
        <FormDialog
          title={t.dialogTitle}
          description={`${farm.farm_name}. ${farmOwnerTexts(farm).join(" ")}`}
          pending={save.isPending}
          open={open}
          onOpenChange={setOpen}
        >
          <FarmOwnerForm
            key={farm.farm_company_id}
            farm={farm}
            shareholders={shareholders}
            save={save}
            onChanged={setFarm}
            onClose={() => setOpen(false)}
          />
        </FormDialog>
      ) : null}
    </section>
  );
}
