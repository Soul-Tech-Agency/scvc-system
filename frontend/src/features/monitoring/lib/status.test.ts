import { describe, expect, it } from "vitest";

import { formatElapsed } from "@/lib/formatters";

import { codecLabel, detailStatus, rejectionTitle, spokenElapsed, spokenStatus, statusLine } from "./status";

const NOW = Date.parse("2026-11-30T12:00:00Z");

function ago(ms: number): string {
  return new Date(NOW - ms).toISOString();
}

const MIN = 60_000;

describe("formatElapsed", () => {
  it.each([
    [30_000, "menos de 1 min", "menos de 1 minuto"],
    [MIN, "1 min", "1 minuto"],
    [25 * MIN, "25 min", "25 minutos"],
    [59 * MIN, "59 min", "59 minutos"],
    [60 * MIN, "1 h", "1 hora"],
    [125 * MIN, "2 h 5 min", "2 horas e 5 minutos"],
    [24 * 60 * MIN, "1 dia", "1 dia"],
    [3 * 24 * 60 * MIN + 5 * MIN, "3 dias", "3 dias"],
  ])("formats %i ms as %s", (elapsed, short, spoken) => {
    expect(formatElapsed(ago(elapsed), NOW)).toBe(short);
    expect(spokenElapsed(ago(elapsed), NOW)).toBe(spoken);
  });

  it("shows under a minute when the device clock is behind the server", () => {
    expect(formatElapsed(new Date(NOW + 5 * MIN).toISOString(), NOW)).toBe("menos de 1 min");
  });
});

describe("statusLine", () => {
  it("shows the time in Brasília for an online camera since today", () => {
    const status = { state: "online", since: "2026-11-30T09:12:00Z", codec: "H264" };
    expect(statusLine(status, NOW)).toBe("Online desde 06:12");
    expect(spokenStatus(status, NOW)).toBe("Online, desde 06:12");
  });

  it("shows the day for an online camera since another day", () => {
    expect(statusLine({ state: "online", since: "2026-11-28T22:10:00Z", codec: null }, NOW)).toBe("Online desde 28/11 às 19:10");
  });

  it("shows the elapsed time offline and the never-connected text", () => {
    expect(statusLine({ state: "offline", since: ago(25 * MIN), codec: null }, NOW)).toBe("Offline há 25 min");
    expect(spokenStatus({ state: "offline", since: ago(25 * MIN), codec: null }, NOW)).toBe("Offline há 25 minutos");
    expect(statusLine({ state: "offline", since: null, codec: null }, NOW)).toBe("Ainda não conectou.");
  });

  it("shows no line for an unknown state", () => {
    expect(statusLine({ state: "starting", since: null, codec: null }, NOW)).toBeNull();
    expect(spokenStatus({ state: "starting", since: null, codec: null }, NOW)).toBe("Status desconhecido");
  });
});

describe("detail texts", () => {
  it("formats the exact time of the status and refusals", () => {
    expect(detailStatus({ state: "online", since: "2026-11-30T09:12:00Z", codec: null })).toBe("Online desde 30/11/2026 às 06:12");
    expect(detailStatus({ state: "offline", since: "2026-11-30T01:10:00Z", codec: null })).toBe("Offline desde 29/11/2026 às 22:10");
    expect(detailStatus({ state: "offline", since: null, codec: null })).toBe("Nunca conectou");
    expect(rejectionTitle("2026-11-30T13:05:00Z")).toBe("Envio recusado em 30/11 às 10:05");
  });

  it("names the codecs", () => {
    expect(codecLabel("H264")).toBe("H.264");
    expect(codecLabel("H265")).toBe("H.265");
    expect(codecLabel("MJPEG")).toBe("MJPEG");
  });
});
