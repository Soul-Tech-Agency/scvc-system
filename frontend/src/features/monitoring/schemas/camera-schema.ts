import { z } from "zod";

import type { Camera, RegisterCameraInput, UpdateCameraBody } from "../api/cameras";

export const CAMERA_TEXT_MAX = 100;

const CONTROL_CHARACTER = /\p{Cc}/u;

export const CAMERA_FIELD_ERRORS = {
  nameBlank: "Informe o nome da câmera.",
  nameInvalid: "O nome tem caracteres inválidos.",
  nameTooLong: "O nome pode ter até 100 caracteres.",
  locationTooLong: "O local pode ter até 100 caracteres.",
};

function length(value: string): number {
  return [...value].length;
}

export const cameraSchema = z.object({
  name: z
    .string()
    .trim()
    .min(1, CAMERA_FIELD_ERRORS.nameBlank)
    .refine((value) => length(value) <= CAMERA_TEXT_MAX, CAMERA_FIELD_ERRORS.nameTooLong)
    .refine((value) => !CONTROL_CHARACTER.test(value), CAMERA_FIELD_ERRORS.nameInvalid),
  location: z
    .string()
    .trim()
    .refine((value) => length(value) <= CAMERA_TEXT_MAX, CAMERA_FIELD_ERRORS.locationTooLong),
});

export type CameraInput = z.input<typeof cameraSchema>;
export type CameraValues = z.output<typeof cameraSchema>;

export const EMPTY_CAMERA: CameraInput = { name: "", location: "" };

export function cameraFormValues(camera: Camera): CameraInput {
  return { name: camera.name, location: camera.location ?? "" };
}

export function registerInputOf(values: CameraValues): RegisterCameraInput {
  return values.location ? { name: values.name, location: values.location } : { name: values.name };
}

export function updateBodyOf(values: CameraValues, shown: Partial<CameraInput> | undefined): UpdateCameraBody {
  const location = values.location || null;
  const shownLocation = shown?.location?.trim() || null;
  return {
    ...(values.name !== shown?.name?.trim() ? { name: values.name } : {}),
    ...(location !== shownLocation ? { location } : {}),
  };
}
