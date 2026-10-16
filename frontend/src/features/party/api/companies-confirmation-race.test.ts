import { HttpResponse } from "msw";
import { afterEach, describe, expect, it, vi } from "vitest";

import { aCompany, aUser, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";

import { registerCompanyOnceConfirmed } from "./companies";

const body = { name: "Fazenda Santa Luzia", document: "52998224725", kind: "farm" } as const;
const FORBIDDEN = errorBody("forbidden", "Você não tem permissão para esta ação.");

describe("registerCompanyOnceConfirmed, the race with the confirmation", () => {
  afterEach(() => {
    vi.useRealTimers();
  });

  it("asks who the user is once, however many times it retries", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    let attempts = 0;
    let identifications = 0;
    server.use(
      http.post("/companies", ({ response }) => {
        attempts += 1;
        return attempts < 5 ? response(403).json(FORBIDDEN) : response(201).json({ data: aCompany() });
      }),
      http.get("/me", ({ response }) => {
        identifications += 1;
        return response(200).json({ data: aUser() });
      }),
    );

    const created = registerCompanyOnceConfirmed(body);
    await vi.advanceTimersByTimeAsync(1_000);

    await expect(created).resolves.toMatchObject({ name: "Cerealista Boa Safra" });
    expect(attempts).toBe(5);
    expect(identifications).toBe(1);
  });

  it("stops at once when a retry meets another refusal, such as a document in use", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    let attempts = 0;
    server.use(
      http.post("/companies", ({ response }) => {
        attempts += 1;
        return attempts < 3
          ? response(403).json(FORBIDDEN)
          : response(409).json(
              errorBody("company_document_in_use", "Já existe uma companhia com este CPF ou CNPJ."),
            );
      }),
      http.get("/me", ({ response }) => response(200).json({ data: aUser() })),
    );

    const created = registerCompanyOnceConfirmed(body);
    const outcome = expect(created).rejects.toMatchObject({ status: 409, code: "company_document_in_use" });
    await vi.advanceTimersByTimeAsync(1_000);

    await outcome;
    expect(attempts).toBe(3);
  });

  it("stops at once when a retry loses the connection", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    let attempts = 0;
    server.use(
      http.post("/companies", ({ response }) => {
        attempts += 1;
        if (attempts === 1) return response(403).json(FORBIDDEN);
        return HttpResponse.error();
      }),
      http.get("/me", ({ response }) => response(200).json({ data: aUser() })),
    );

    const created = registerCompanyOnceConfirmed(body);
    const outcome = expect(created).rejects.toMatchObject({ code: "network" });
    await vi.advanceTimersByTimeAsync(1_000);

    await outcome;
    expect(attempts).toBe(2);
  });

  it("does not retry a server failure", async () => {
    let attempts = 0;
    server.use(
      http.post("/companies", ({ response }) => {
        attempts += 1;
        return response(500).json(errorBody("internal", "Erro interno. Tente novamente."));
      }),
    );

    await expect(registerCompanyOnceConfirmed(body)).rejects.toMatchObject({ status: 500 });
    expect(attempts).toBe(1);
  });

  it("does not retry a 403 that is not the lack of permission", async () => {
    let attempts = 0;
    server.use(
      http.post("/companies", ({ response }) => {
        attempts += 1;
        return response(403).json(errorBody("origin_not_allowed", "Origem não permitida."));
      }),
    );

    await expect(registerCompanyOnceConfirmed(body)).rejects.toMatchObject({
      status: 403,
      code: "origin_not_allowed",
    });
    expect(attempts).toBe(1);
  });

  it("waits about 200 ms before the first retry, not a whole second", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    const times: number[] = [];
    server.use(
      http.post("/companies", ({ response }) => {
        times.push(Date.now());
        return times.length === 1 ? response(403).json(FORBIDDEN) : response(201).json({ data: aCompany() });
      }),
      http.get("/me", ({ response }) => response(200).json({ data: aUser() })),
    );

    const created = registerCompanyOnceConfirmed(body);
    await vi.advanceTimersByTimeAsync(600);

    await expect(created).resolves.toBeTruthy();
    expect(times[1] - times[0]).toBeLessThan(500);
  });
});
