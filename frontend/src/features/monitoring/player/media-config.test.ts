import { describe, expect, it } from "vitest";

import { mediaOrigin, mediaUrlsAllowed } from "./media-config";

describe("mediaOrigin", () => {
  it("accepts https, and http only in development", () => {
    expect(mediaOrigin("https://media.exemplo.com.br/x", "production")).toBe("https://media.exemplo.com.br");
    expect(mediaOrigin("http://localhost:8889", "development")).toBe("http://localhost:8889");
    expect(mediaOrigin("http://media.exemplo.com.br", "production")).toBeNull();
    expect(mediaOrigin("ftp://media.exemplo.com.br", "development")).toBeNull();
    expect(mediaOrigin("", "production")).toBeNull();
    expect(mediaOrigin("not a url", "production")).toBeNull();
  });
});

describe("mediaUrlsAllowed", () => {
  const origin = "https://media.exemplo.com.br";
  it("allows only both URLs on the media origin", () => {
    expect(mediaUrlsAllowed({ whep_url: `${origin}/a/whep`, hls_url: `${origin}/a/index.m3u8` }, origin)).toBe(true);
    expect(mediaUrlsAllowed({ whep_url: "https://other.example/a/whep", hls_url: `${origin}/a/index.m3u8` }, origin)).toBe(false);
    expect(mediaUrlsAllowed({ whep_url: `${origin}/a/whep`, hls_url: "https://other.example/a/index.m3u8" }, origin)).toBe(false);
    expect(mediaUrlsAllowed({ whep_url: `${origin}/a/whep`, hls_url: `${origin}/a/index.m3u8` }, null)).toBe(false);
  });
});
