import { afterEach, describe, expect, it, vi } from "vitest";

const originalArgv = process.argv;

async function loadConfigDuring(
  command: string,
  environment: Record<string, string>,
) {
  vi.resetModules();
  process.argv = [originalArgv[0], "next", command];
  for (const [name, value] of Object.entries(environment)) {
    vi.stubEnv(name, value);
  }
  return import("../next.config");
}

describe("next.config guard for NEXT_PUBLIC_API_URL", () => {
  afterEach(() => {
    process.argv = originalArgv;
    vi.unstubAllEnvs();
  });

  it("refuses a production build without the API's address", async () => {
    await expect(
      loadConfigDuring("build", { NODE_ENV: "production", NEXT_PUBLIC_API_URL: "" }),
    ).rejects.toThrow(/NEXT_PUBLIC_API_URL/);
  });

  it("refuses a production build with an address that is not a URL", async () => {
    await expect(
      loadConfigDuring("build", {
        NODE_ENV: "production",
        NEXT_PUBLIC_API_URL: "api.exemplo.com.br",
      }),
    ).rejects.toThrow(/NEXT_PUBLIC_API_URL/);
  });

  it("refuses a production build when the scheme was forgotten before the port", async () => {
    await expect(
      loadConfigDuring("build", {
        NODE_ENV: "production",
        NEXT_PUBLIC_API_URL: "localhost:8080",
      }),
    ).rejects.toThrow(/NEXT_PUBLIC_API_URL/);
  });

  it.each(["ftp://api.exemplo.com.br", "javascript:alert(1)", "api.exemplo.com.br:443"])(
    "refuses a production build with %s, which is not an http or https address",
    async (url) => {
      await expect(
        loadConfigDuring("build", { NODE_ENV: "production", NEXT_PUBLIC_API_URL: url }),
      ).rejects.toThrow(/NEXT_PUBLIC_API_URL/);
    },
  );

  it.each(["https://api.exemplo.com.br", "http://localhost:8080"])(
    "accepts a production build with %s",
    async (url) => {
      await expect(
        loadConfigDuring("build", { NODE_ENV: "production", NEXT_PUBLIC_API_URL: url }),
      ).resolves.toBeDefined();
    },
  );

  it("lets the server start and development run without the address", async () => {
    await expect(
      loadConfigDuring("start", { NODE_ENV: "production", NEXT_PUBLIC_API_URL: "" }),
    ).resolves.toBeDefined();
    await expect(
      loadConfigDuring("dev", { NODE_ENV: "development", NEXT_PUBLIC_API_URL: "" }),
    ).resolves.toBeDefined();
  });

  it("refuses a production build with a video server address that is not a URL, and allows it empty", async () => {
    await expect(
      loadConfigDuring("build", {
        NODE_ENV: "production",
        NEXT_PUBLIC_API_URL: "https://api.exemplo.com.br",
        NEXT_PUBLIC_MEDIA_URL: "media.exemplo.com.br",
      }),
    ).rejects.toThrow(/NEXT_PUBLIC_MEDIA_URL/);
    await expect(
      loadConfigDuring("build", {
        NODE_ENV: "production",
        NEXT_PUBLIC_API_URL: "https://api.exemplo.com.br",
        NEXT_PUBLIC_MEDIA_URL: "",
      }),
    ).resolves.toBeDefined();
  });

  it.each(["https://*.exemplo.com.br", "https://*", "http://media.exemplo.com.br"])(
    "refuses a production build with the video server address %s",
    async (url) => {
      await expect(
        loadConfigDuring("build", {
          NODE_ENV: "production",
          NEXT_PUBLIC_API_URL: "https://api.exemplo.com.br",
          NEXT_PUBLIC_MEDIA_URL: url,
        }),
      ).rejects.toThrow(/NEXT_PUBLIC_MEDIA_URL/);
    },
  );
});
