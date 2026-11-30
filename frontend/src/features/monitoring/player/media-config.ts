export function mediaOrigin(
  value: string | undefined = process.env.NEXT_PUBLIC_MEDIA_URL,
  environment: string | undefined = process.env.NODE_ENV,
): string | null {
  if (!value) return null;
  try {
    const url = new URL(value);
    if (url.protocol === "https:" || (url.protocol === "http:" && environment === "development")) return url.origin;
    return null;
  } catch {
    return null;
  }
}

export function isOnOrigin(url: string, origin: string): boolean {
  try {
    return new URL(url).origin === origin;
  } catch {
    return false;
  }
}

export function mediaUrlsAllowed(urls: { whep_url: string; hls_url: string }, origin: string | null): boolean {
  return origin !== null && isOnOrigin(urls.whep_url, origin) && isOnOrigin(urls.hls_url, origin);
}
