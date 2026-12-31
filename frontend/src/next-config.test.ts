import { afterEach, describe, expect, it, vi } from "vitest";

async function loadHeaders(environment: Record<string, string | undefined>) {
  vi.resetModules();
  for (const [name, value] of Object.entries(environment)) {
    if (value === undefined) vi.stubEnv(name, "");
    else vi.stubEnv(name, value);
  }
  const { default: config } = await import("../next.config");
  const rules = (await config.headers?.()) ?? [];
  const headers = new Map(rules.flatMap((rule) => rule.headers).map((h) => [h.key, h.value]));
  return { rules, headers };
}

function directives(policy: string): Map<string, string[]> {
  return new Map(
    policy
      .split(";")
      .map((part) => part.trim())
      .filter(Boolean)
      .map((part) => {
        const [name, ...values] = part.split(/\s+/);
        return [name, values] as const;
      }),
  );
}

async function policyFor(environment: Record<string, string | undefined>) {
  const { headers } = await loadHeaders(environment);
  return directives(headers.get("Content-Security-Policy") ?? "");
}

describe("security headers in next.config", () => {
  afterEach(() => {
    vi.unstubAllEnvs();
  });

  it("applies to every path", async () => {
    const { rules } = await loadHeaders({ NODE_ENV: "production" });

    expect(rules.map((rule) => rule.source)).toEqual(["/(.*)"]);
  });

  it("sends the five protections the rules ask for", async () => {
    const { headers } = await loadHeaders({ NODE_ENV: "production" });

    expect(headers.get("Content-Security-Policy")).toContain("frame-ancestors 'none'");
    expect(headers.get("Referrer-Policy")).toBe("strict-origin-when-cross-origin");
    expect(headers.get("X-Content-Type-Options")).toBe("nosniff");
    expect(headers.get("Permissions-Policy")).toContain("camera=()");
  });

  it("lets the page show photos and play videos from blob URLs, and never opens the camera", async () => {
    const { headers } = await loadHeaders({ NODE_ENV: "production" });
    const csp = directives(headers.get("Content-Security-Policy") ?? "");

    expect(csp.get("img-src")).toEqual(["'self'", "blob:", "data:"]);
    expect(csp.get("media-src")).toEqual(["'self'", "blob:"]);
    expect(headers.get("Permissions-Policy")).toContain("camera=()");
  });

  it("allows workers from the page itself and from blob URLs, only for the HEIC decoder, and leaves script-src as it is", async () => {
    const csp = await policyFor({ NODE_ENV: "production" });

    expect(csp.get("worker-src")).toEqual(["'self'", "blob:"]);
    expect(csp.get("script-src")).toEqual(["'self'", "'unsafe-inline'"]);
  });

  it("lets a hidden frame of the page print a stored PDF from a blob URL, and still refuses to be framed", async () => {
    const csp = await policyFor({ NODE_ENV: "production" });

    expect(csp.get("frame-src")).toEqual(["blob:"]);
    expect(csp.get("frame-ancestors")).toEqual(["'none'"]);
  });

  it("lets the page connect only to itself when no API URL is set", async () => {
    const csp = await policyFor({ NODE_ENV: "production", NEXT_PUBLIC_API_URL: undefined });

    expect(csp.get("connect-src")).toEqual(["'self'"]);
    expect(csp.has("upgrade-insecure-requests")).toBe(false);
  });

  it("adds the API's origin, and only the origin, to connect-src", async () => {
    const csp = await policyFor({
      NODE_ENV: "production",
      NEXT_PUBLIC_API_URL: "https://api.exemplo.com.br/v1/",
    });

    expect(csp.get("connect-src")).toEqual(["'self'", "https://api.exemplo.com.br"]);
  });

  it("upgrades insecure requests when the API is on https", async () => {
    const csp = await policyFor({
      NODE_ENV: "production",
      NEXT_PUBLIC_API_URL: "https://api.exemplo.com.br",
    });

    expect(csp.has("upgrade-insecure-requests")).toBe(true);
  });

  it("allows a local http API for development without upgrading", async () => {
    const csp = await policyFor({
      NODE_ENV: "development",
      NEXT_PUBLIC_API_URL: "http://localhost:8080",
    });

    expect(csp.get("connect-src")).toEqual(["'self'", "http://localhost:8080"]);
    expect(csp.has("upgrade-insecure-requests")).toBe(false);
  });

  it("ignores an API URL that is not a URL", async () => {
    const csp = await policyFor({
      NODE_ENV: "production",
      NEXT_PUBLIC_API_URL: "api.exemplo.com.br",
    });

    expect(csp.get("connect-src")).toEqual(["'self'"]);
  });

  it("allows eval only in development", async () => {
    const development = await policyFor({ NODE_ENV: "development" });
    const production = await policyFor({ NODE_ENV: "production" });

    expect(development.get("script-src")).toContain("'unsafe-eval'");
    expect(production.get("script-src")).not.toContain("'unsafe-eval'");
  });

  it("never opens a source to every origin", async () => {
    const csp = await policyFor({
      NODE_ENV: "production",
      NEXT_PUBLIC_API_URL: "https://api.exemplo.com.br",
    });

    for (const [name, values] of csp) {
      expect(values, name).not.toContain("*");
      expect(values, name).not.toContain("https:");
      expect(values, name).not.toContain("http:");
    }
    expect(csp.get("script-src")).not.toContain("data:");
  });

  it("does not announce the framework", async () => {
    vi.resetModules();
    const { default: config } = await import("../next.config");

    expect(config.poweredByHeader).toBe(false);
  });

  it("adds the video server's origin to connect-src and media-src, and nothing when it is empty", async () => {
    const withMedia = await policyFor({
      NODE_ENV: "production",
      NEXT_PUBLIC_API_URL: "https://api.exemplo.com.br",
      NEXT_PUBLIC_MEDIA_URL: "https://media.exemplo.com.br/cam/",
    });
    expect(withMedia.get("connect-src")).toEqual(["'self'", "https://api.exemplo.com.br", "https://media.exemplo.com.br"]);
    expect(withMedia.get("media-src")).toEqual(["'self'", "blob:", "https://media.exemplo.com.br"]);

    const without = await policyFor({ NODE_ENV: "production", NEXT_PUBLIC_API_URL: "https://api.exemplo.com.br", NEXT_PUBLIC_MEDIA_URL: undefined });
    expect(without.get("connect-src")).toEqual(["'self'", "https://api.exemplo.com.br"]);
    expect(without.get("media-src")).toEqual(["'self'", "blob:"]);
  });

  it("leaves a wildcard or plain-http video server out of the policy outside development", async () => {
    for (const url of ["https://*.exemplo.com.br", "http://media.exemplo.com.br"]) {
      const csp = await policyFor({ NODE_ENV: "production", NEXT_PUBLIC_API_URL: "https://api.exemplo.com.br", NEXT_PUBLIC_MEDIA_URL: url });
      expect(csp.get("connect-src")).toEqual(["'self'", "https://api.exemplo.com.br"]);
      expect(csp.get("media-src")).toEqual(["'self'", "blob:"]);
    }
  });
});

describe("credit cards in next.config", () => {
  afterEach(() => {
    vi.unstubAllEnvs();
  });

  async function offeredWith(value: string | undefined) {
    vi.resetModules();
    vi.stubEnv("E2E_CREDIT_CARDS", value);
    const { default: config } = await import("../next.config");
    const { CREDIT_CARDS_OFFERED } = await import("@/features/finance/lib/credit-cards");
    return { env: config.env, offered: CREDIT_CARDS_OFFERED };
  }

  it("keeps them off in a build without the browser tests' variable, or with any other value", async () => {
    for (const value of [undefined, "", "true", "1"]) {
      expect(await offeredWith(value)).toEqual({ env: undefined, offered: false });
    }
  });

  it("offers them only in the build of the browser tests", async () => {
    expect(await offeredWith("on")).toEqual({ env: { E2E_CREDIT_CARDS: "on" }, offered: true });
  });
});

describe("addresses of the removed screens in next.config", () => {
  async function redirectsOf() {
    vi.resetModules();
    const { default: config } = await import("../next.config");
    return (await config.redirects?.()) ?? [];
  }

  it("sends each one to a living screen, without being kept by the browser for good", async () => {
    const redirects = await redirectsOf();

    expect(redirects.map(({ source, destination }) => [source, destination])).toEqual([
      ["/secagem/:path*", "/"],
      ["/comercial/capacidade-de-recebimento", "/painel"],
      ["/comercial/padroes-de-classificacao/:path*", "/comercial/contratos"],
      ["/financeiro/resumo-por-categoria", "/financeiro/categorias"],
      ["/financeiro/relatorio-de-gastos/:path*", "/financeiro/lancamentos"],
      ["/financeiro/posicao-de-socios/:partnerId", "/parceiros/:partnerId/posicao"],
    ]);
    expect(redirects.every((redirect) => "permanent" in redirect && redirect.permanent === false)).toBe(true);
  });
});
