export type PublishUrlParts = { server: string; key: string };

export function splitPublishUrl(url: string, cameraId: string): PublishUrlParts | null {
  const marker = `/in/${cameraId}`;
  const index = url.indexOf(marker);
  if (index < 0) return null;
  return { server: url.slice(0, index + "/in".length), key: url.slice(index + "/in/".length) };
}
