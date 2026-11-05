function readFile(file: Blob): Promise<Uint8Array> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(new Uint8Array(reader.result as ArrayBuffer));
    reader.onerror = () => reject(reader.error);
    reader.readAsArrayBuffer(file);
  });
}

/** jsdom's FormData cannot go through Node's fetch, so the parts are written by hand. */
async function encodeMultipart(form: FormData): Promise<{ bytes: Uint8Array; boundary: string }> {
  const boundary = `----test${Math.random().toString(16).slice(2)}`;
  const encoder = new TextEncoder();
  const chunks: Uint8Array[] = [];
  for (const [name, value] of form.entries()) {
    if (typeof value === "string") {
      chunks.push(encoder.encode(`--${boundary}\r\nContent-Disposition: form-data; name="${name}"\r\n\r\n${value}\r\n`));
    } else {
      chunks.push(encoder.encode(`--${boundary}\r\nContent-Disposition: form-data; name="${name}"; filename="${value.name}"\r\nContent-Type: ${value.type || "application/octet-stream"}\r\n\r\n`));
      chunks.push(await readFile(value));
      chunks.push(encoder.encode("\r\n"));
    }
  }
  chunks.push(encoder.encode(`--${boundary}--\r\n`));
  const bytes = new Uint8Array(chunks.reduce((sum, chunk) => sum + chunk.length, 0));
  let at = 0;
  for (const chunk of chunks) {
    bytes.set(chunk, at);
    at += chunk.length;
  }
  return { bytes, boundary };
}

/** jsdom's XHR enforces CORS; the component tests run the upload through fetch, which MSW answers directly. */
export class XhrOverFetch {
  upload: { onprogress: ((event: ProgressEvent) => void) | null } = { onprogress: null };
  withCredentials = false;
  status = 0;
  responseText = "";
  onload: (() => void) | null = null;
  onerror: (() => void) | null = null;
  ontimeout: (() => void) | null = null;
  onabort: (() => void) | null = null;
  private method = "GET";
  private url = "";
  private headers = new Headers();
  private response: Response | null = null;
  private controller = new AbortController();

  open(method: string, url: string) {
    this.method = method;
    this.url = url;
  }

  setRequestHeader(name: string, value: string) {
    this.headers.set(name, value);
  }

  getResponseHeader(name: string) {
    return this.response?.headers.get(name) ?? null;
  }

  abort() {
    this.controller.abort();
    this.onabort?.();
  }

  send(body: FormData) {
    encodeMultipart(body)
      .then(({ bytes, boundary }) => {
        this.headers.set("Content-Type", `multipart/form-data; boundary=${boundary}`);
        return fetch(this.url, { method: this.method, headers: this.headers, body: bytes as unknown as BodyInit, signal: this.controller.signal });
      })
      .then(
      async (response) => {
        this.response = response;
        this.status = response.status;
        this.responseText = await response.text();
        this.onload?.();
      },
      () => {
        if (!this.controller.signal.aborted) this.onerror?.();
      },
    );
  }
}
