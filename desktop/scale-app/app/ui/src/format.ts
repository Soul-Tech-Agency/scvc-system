export function maskDate(input: string): string {
  const digits = input.replace(/\D/g, "").slice(0, 8);
  if (digits.length <= 2) return digits;
  if (digits.length <= 4) return `${digits.slice(0, 2)}/${digits.slice(2)}`;
  return `${digits.slice(0, 2)}/${digits.slice(2, 4)}/${digits.slice(4)}`;
}

export interface Ymd {
  y: number;
  m: number;
  d: number;
}

export function parseBrDate(value: string): Ymd | null {
  const match = /^(\d{2})\/(\d{2})\/(\d{4})$/.exec(value.trim());
  if (!match) return null;
  const [d, m, y] = [Number(match[1]), Number(match[2]), Number(match[3])];
  const date = new Date(Date.UTC(y, m - 1, d));
  if (date.getUTCFullYear() !== y || date.getUTCMonth() !== m - 1 || date.getUTCDate() !== d) {
    return null;
  }
  return { y, m, d };
}

export function compareYmd(a: Ymd, b: Ymd): number {
  return a.y - b.y || a.m - b.m || a.d - b.d;
}

export function isoToBr(iso: string): string {
  const match = /^(\d{4})-(\d{2})-(\d{2})$/.exec(iso);
  return match ? `${match[3]}/${match[2]}/${match[1]}` : "";
}

export function brToIso(value: string): string {
  const ymd = parseBrDate(value);
  if (!ymd) return "";
  const pad = (n: number, size = 2) => String(n).padStart(size, "0");
  return `${pad(ymd.y, 4)}-${pad(ymd.m)}-${pad(ymd.d)}`;
}

const EARLIEST: Ymd = { y: 2000, m: 1, d: 1 };

export function startDateError(value: string, today: string): string | null {
  if (!value.trim()) return "Escolha a data inicial.";
  const date = parseBrDate(value);
  if (!date) return "Digite uma data válida, como 01/10/2026.";
  const now = parseBrDate(today);
  if (now && compareYmd(date, now) > 0) return "A data não pode ser no futuro.";
  if (compareYmd(date, EARLIEST) < 0) return "Digite uma data válida.";
  return null;
}

export function isBefore(value: string, limit: string): boolean {
  const a = parseBrDate(value);
  const b = parseBrDate(limit);
  return a !== null && b !== null && compareYmd(a, b) < 0;
}

const UUID = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i;
const SERVER = /^[^\s\\,]+(\\[^\s\\,]+)?(,\d{1,5})?$/;

export function urlError(value: string): string | null {
  const v = value.trim();
  if (!v) return "Informe o endereço do sistema.";
  let url: URL;
  try {
    url = new URL(v);
  } catch {
    return "O endereço deve começar com https://.";
  }
  if (url.username || url.password) return "O endereço não pode ter usuário ou senha.";
  const local = url.hostname === "localhost" || url.hostname === "127.0.0.1";
  if (url.protocol === "https:" || (url.protocol === "http:" && local)) return null;
  return "O endereço deve começar com https://.";
}

export function keyError(value: string, saved: boolean): string | null {
  const v = value;
  if (!v) return saved ? null : "Informe a chave de integração.";
  const dot = v.indexOf(".");
  if (dot <= 0 || dot === v.length - 1 || /\s/.test(v)) {
    return "Cole a chave inteira, como o sistema mostrou.";
  }
  return null;
}

export function scaleIdError(value: string): string | null {
  const v = value.trim();
  if (!v) return "Informe o identificador da balança.";
  if (!UUID.test(v)) {
    return "O identificador tem o formato 00000000-0000-0000-0000-000000000000.";
  }
  return null;
}

export function serverError(value: string): string | null {
  const v = value.trim();
  if (!v) return "Informe o servidor do banco de dados.";
  const port = /,(\d+)$/.exec(v);
  if (!SERVER.test(v) || (port && (Number(port[1]) < 1 || Number(port[1]) > 65535))) {
    return "Digite o servidor como localhost\\SQLEXPRESS ou servidor,1433.";
  }
  return null;
}

export function windowDaysError(value: string): string | null {
  const v = value.trim();
  if (!v) return null;
  const n = Number(v);
  if (!/^\d+$/.test(v) || n < 1 || n > 90) return "Digite de 1 a 90 dias.";
  return null;
}

export function toleranceError(value: string): string | null {
  const v = value.trim();
  if (!v) return null;
  const n = Number(v.replace(",", "."));
  if (!/^\d+([.,]\d{1,3})?$/.test(v) || n > 100) return "Digite de 0 a 100 kg, com até 3 casas decimais.";
  return null;
}

export function fixErrorsSummary(count: number): string {
  return count === 1 ? "Corrija 1 campo para salvar." : `Corrija ${count} campos para salvar.`;
}

export function trimUrl(value: string): string {
  return value.trim().replace(/\/+$/, "");
}

export function count(n: number): string {
  if (n > 999) return "999+";
  return String(n);
}

export function hhmm(date: Date): string {
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${pad(date.getHours())}:${pad(date.getMinutes())}`;
}
