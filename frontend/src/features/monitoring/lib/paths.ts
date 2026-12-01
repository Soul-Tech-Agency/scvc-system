export const CAMERAS_PATH = "/cameras";
export const NEW_CAMERA_PATH = "/cameras/nova";

export function cameraHref(id: string): string {
  return `${CAMERAS_PATH}/${id}`;
}

export function cameraConfigHref(id: string): string {
  return `${cameraHref(id)}/configuracao`;
}
