const KILOBYTE = 1_024;
const MEGABYTE = KILOBYTE * KILOBYTE;

const wholeNumber = new Intl.NumberFormat("pt-BR", { maximumFractionDigits: 0 });
const oneDecimal = new Intl.NumberFormat("pt-BR", {
  minimumFractionDigits: 1,
  maximumFractionDigits: 1,
});

export function formatFileSize(bytes: number): string {
  const kilobytes = Math.max(bytes > 0 ? 1 : 0, Math.round(bytes / KILOBYTE));
  if (kilobytes < KILOBYTE) {
    return `${wholeNumber.format(kilobytes)} KB`;
  }
  return `${oneDecimal.format(Math.round((bytes * 10) / MEGABYTE) / 10)} MB`;
}

export function formatSentSize(sent: number, total: number): string {
  const whole = formatFileSize(total);
  const megabytes = whole.endsWith("MB");
  const part = megabytes
    ? oneDecimal.format(Math.round((sent * 10) / MEGABYTE) / 10)
    : wholeNumber.format(Math.round(sent / KILOBYTE));
  return `${part} de ${whole}`;
}

export function fileExtension(name: string): string {
  const dot = name.lastIndexOf(".");
  return dot <= 0 ? "" : name.slice(dot).toLowerCase();
}

export function fileNameFromDisposition(header: string | null): string | null {
  if (!header) return null;
  const encoded = /filename\*\s*=\s*(?:UTF-8|utf-8)''([^;]+)/.exec(header);
  if (encoded) {
    try {
      return decodeURIComponent(encoded[1].trim().replace(/^"|"$/g, ""));
    } catch {
      return null;
    }
  }
  const plain = /filename\s*=\s*("([^"]*)"|[^;]+)/.exec(header);
  if (!plain) return null;
  const name = (plain[2] ?? plain[1]).trim();
  return name === "" ? null : name;
}

export const DOWNLOAD_LIFETIME_MS = 10 * 60_000;

export function saveBlob(blob: Blob, fileName: string): void {
  const url = URL.createObjectURL(blob);
  const link = document.createElement("a");
  link.href = url;
  link.download = fileName;
  link.rel = "noopener";
  document.body.append(link);
  link.click();
  link.remove();
  window.setTimeout(() => URL.revokeObjectURL(url), DOWNLOAD_LIFETIME_MS);
}
