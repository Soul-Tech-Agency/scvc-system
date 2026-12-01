"use client";

import type { Control } from "react-hook-form";

import { FormField } from "@/components/shared/form-field";
import { Input } from "@/components/ui/input";

import { CAMERA_TEXT_MAX, type CameraInput, type CameraValues } from "../schemas/camera-schema";

export const FIELD_TEXTS = {
  name: "Nome da câmera",
  namePlaceholder: "Ex.: Portaria",
  location: "Local",
  locationPlaceholder: "Ex.: Silo 2, entrada do barracão",
  locationHelp: "Onde a câmera está. Ajuda a achar a câmera na lista.",
};

export function CameraFields({ control, autoFocus = false }: { control: Control<CameraInput, unknown, CameraValues>; autoFocus?: boolean }) {
  return (
    <>
      <FormField
        control={control}
        name="name"
        label={FIELD_TEXTS.name}
        render={({ field, controlProps }) => (
          <Input
            {...controlProps}
            {...field}
            autoFocus={autoFocus}
            placeholder={FIELD_TEXTS.namePlaceholder}
            maxLength={CAMERA_TEXT_MAX}
            autoComplete="off"
            className="max-md:h-11"
          />
        )}
      />
      <FormField
        control={control}
        name="location"
        label={FIELD_TEXTS.location}
        optional
        description={FIELD_TEXTS.locationHelp}
        render={({ field, controlProps }) => (
          <Input
            {...controlProps}
            {...field}
            placeholder={FIELD_TEXTS.locationPlaceholder}
            maxLength={CAMERA_TEXT_MAX}
            autoComplete="off"
            className="max-md:h-11"
          />
        )}
      />
    </>
  );
}
