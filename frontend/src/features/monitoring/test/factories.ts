import type { Camera, PublishUrls, ViewerToken } from "../api/cameras";

export const CAMERA_ID = "0a000000-0000-4000-8000-000000000001";
export const OTHER_CAMERA_ID = "0a000000-0000-4000-8000-000000000002";
export const MEDIA_URL = "https://media.exemplo.com.br";
export const SECRET = "q8ZkSecretValue";

export function aCamera(overrides: Partial<Camera> = {}): Camera {
  return {
    id: CAMERA_ID,
    name: "Portaria",
    location: "Entrada da fazenda",
    retention_days: 7,
    status: { state: "online", since: "2026-11-30T09:12:00Z", codec: "H264" },
    last_rejection: null,
    audio_detected: false,
    created_at: "2026-11-28T12:40:00Z",
    deleted_at: null,
    ...overrides,
  };
}

export function publishUrlsFor(id: string = CAMERA_ID): PublishUrls {
  return {
    url: `rtmp://media.exemplo.com.br:1935/in/${id}?user=scvc&pass=${SECRET}`,
    path_form_url: `rtmp://media.exemplo.com.br:1935/in/${id}/${SECRET}`,
  };
}

export function aViewerToken(overrides: Partial<ViewerToken> = {}): ViewerToken {
  return {
    token: "v1.payload.signature",
    expires_at: "2026-11-30T12:01:00Z",
    session_seconds: 900,
    whep_url: `${MEDIA_URL}/cam/${CAMERA_ID}/whep`,
    hls_url: `${MEDIA_URL}/cam/${CAMERA_ID}/index.m3u8`,
    status: { state: "online", since: "2026-11-30T09:12:00Z", codec: "H264" },
    ...overrides,
  };
}

export function aCatalog({
  cameras = "on",
  extra = [],
}: { cameras?: "off" | "not_configured" | "on" | "legacy"; extra?: string[] } = {}) {
  const codes = ["camera:create", "camera:read", "camera:update", "camera:delete", "camera:watch"];
  if (cameras === "off") return { data: ["member:read", ...extra], implied: {}, not_configured: [] };
  if (cameras === "legacy") return { data: ["member:read", ...codes, ...extra] };
  return {
    data: ["member:read", ...codes, ...extra],
    implied: { "camera:watch": ["camera:read"] },
    not_configured: cameras === "not_configured" ? codes : [],
  };
}
