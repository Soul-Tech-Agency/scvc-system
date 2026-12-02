import { expect, test } from "@playwright/test";

const ROUTES = ["/rota-que-nao-existe", "/outra/rota/mais/funda"];
const MEDIA_ORIGINS = process.env.NEXT_PUBLIC_MEDIA_URL ? [new URL(process.env.NEXT_PUBLIC_MEDIA_URL).origin] : [];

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

for (const route of ROUTES) {
  test.describe(`headers of ${route}`, () => {
    test("forbids framing, plugins, and other bases and form targets", async ({ request }) => {
      const response = await request.get(route);
      const csp = directives(response.headers()["content-security-policy"] ?? "");

      expect(csp.get("frame-ancestors")).toEqual(["'none'"]);
      expect(csp.get("object-src")).toEqual(["'none'"]);
      expect(csp.get("base-uri")).toEqual(["'self'"]);
      expect(csp.get("form-action")).toEqual(["'self'"]);
      expect(csp.get("default-src")).toEqual(["'self'"]);
    });

    test("allows inline scripts and styles for Next but never eval in production", async ({ request }) => {
      const response = await request.get(route);
      const csp = directives(response.headers()["content-security-policy"] ?? "");

      expect(csp.get("script-src")).toEqual(["'self'", "'unsafe-inline'"]);
      expect(csp.get("style-src")).toEqual(["'self'", "'unsafe-inline'"]);
    });

    test("lets the page talk only to itself and to the API's origin", async ({ request }) => {
      const response = await request.get(route);
      const csp = directives(response.headers()["content-security-policy"] ?? "");

      const connect = csp.get("connect-src") ?? [];
      expect(connect[0]).toBe("'self'");
      expect(connect).toHaveLength(2 + MEDIA_ORIGINS.length);
      expect(connect[1]).toMatch(/^https?:\/\/[^*/]+$/);
      expect(connect.slice(2)).toEqual(MEDIA_ORIGINS);
      expect(csp.get("img-src")).toEqual(["'self'", "blob:", "data:"]);
      expect(csp.get("media-src")).toEqual(["'self'", "blob:", ...MEDIA_ORIGINS]);
      expect(csp.get("font-src")).toEqual(["'self'"]);
    });

    test("sends the other protective headers and hides the framework", async ({ request }) => {
      const headers = (await request.get(route)).headers();

      expect(headers["x-content-type-options"]).toBe("nosniff");
      expect(headers["referrer-policy"]).toBe("strict-origin-when-cross-origin");
      expect(headers["permissions-policy"]).toContain("camera=()");
      expect(headers["permissions-policy"]).toContain("microphone=()");
      expect(headers["permissions-policy"]).toContain("geolocation=()");
      expect(headers["x-powered-by"]).toBeUndefined();
    });

    test("asks browsers to use HTTPS for two years, on every subdomain", async ({ request }) => {
      const headers = (await request.get(route)).headers();

      expect(headers["strict-transport-security"]).toBe("max-age=63072000; includeSubDomains");
    });
  });
}
