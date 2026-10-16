if (typeof globalThis.process === "undefined") {
  Object.assign(globalThis, { process: { env: { NEXT_PUBLIC_API_URL: "http://localhost:8080" } } });
}
