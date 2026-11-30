import { ConnectionError, type Connection, type ConnectionEvents } from "./connection";

export const ICE_CONNECT_TIMEOUT_MS = 5_000;
export const WHEP_REQUEST_TIMEOUT_MS = 10_000;
const GATHERING_WAIT_MS = 1_500;

export function hasWebRtc(): boolean {
  return typeof window !== "undefined" && typeof window.RTCPeerConnection === "function";
}

function waitForGathering(peer: RTCPeerConnection): Promise<void> {
  if (peer.iceGatheringState === "complete") return Promise.resolve();
  return new Promise((resolve) => {
    const timer = window.setTimeout(done, GATHERING_WAIT_MS);
    function done() {
      window.clearTimeout(timer);
      peer.removeEventListener("icegatheringstatechange", check);
      resolve();
    }
    function check() {
      if (peer.iceGatheringState === "complete") done();
    }
    peer.addEventListener("icegatheringstatechange", check);
  });
}

async function postOffer(url: string, token: string, sdp: string): Promise<{ status: number; location: string | null; answer: string }> {
  const abort = new AbortController();
  const timer = window.setTimeout(() => abort.abort(), WHEP_REQUEST_TIMEOUT_MS);
  try {
    const response = await fetch(url, {
      method: "POST",
      headers: { "Content-Type": "application/sdp", Authorization: `Bearer ${token}` },
      body: sdp,
      signal: abort.signal,
    });
    const answer = response.status === 201 ? await response.text() : "";
    return { status: response.status, location: response.headers.get("Location"), answer };
  } catch {
    throw new ConnectionError(abort.signal.aborted ? "timeout" : "failed");
  } finally {
    window.clearTimeout(timer);
  }
}

export function sessionUrl(header: string | null, url: string): string | null {
  if (!header) return null;
  try {
    const resolved = new URL(header, url);
    return resolved.origin === new URL(url).origin ? resolved.toString() : null;
  } catch {
    return null;
  }
}

function waitForConnected(peer: RTCPeerConnection): Promise<void> {
  return new Promise((resolve, reject) => {
    if (peer.iceConnectionState === "connected" || peer.iceConnectionState === "completed") {
      resolve();
      return;
    }
    const timer = window.setTimeout(() => finish(new ConnectionError("timeout")), ICE_CONNECT_TIMEOUT_MS);
    function finish(error?: ConnectionError) {
      window.clearTimeout(timer);
      peer.removeEventListener("iceconnectionstatechange", check);
      if (error) reject(error);
      else resolve();
    }
    function check() {
      const state = peer.iceConnectionState;
      if (state === "connected" || state === "completed") finish();
      else if (state === "failed" || state === "closed") finish(new ConnectionError("failed"));
    }
    peer.addEventListener("iceconnectionstatechange", check);
  });
}

export async function connectWhep(
  video: HTMLVideoElement,
  url: string,
  token: string,
  events: ConnectionEvents,
): Promise<Connection> {
  const peer = new RTCPeerConnection();
  let location: string | null = null;
  let closed = false;
  const onPlaying = () => events.onPlaying();
  const onError = () => events.onDecodeError();

  const close = () => {
    if (closed) return;
    closed = true;
    video.removeEventListener("playing", onPlaying);
    video.removeEventListener("error", onError);
    peer.close();
    if (location) {
      void fetch(location, { method: "DELETE", headers: { Authorization: `Bearer ${token}` } }).catch(() => undefined);
    }
  };

  try {
    peer.addTransceiver("video", { direction: "recvonly" });
    peer.addEventListener("track", (event) => {
      video.srcObject = event.streams[0] ?? new MediaStream([event.track]);
    });
    video.addEventListener("playing", onPlaying);
    video.addEventListener("error", onError);
    await peer.setLocalDescription(await peer.createOffer());
    await waitForGathering(peer);
    const response = await postOffer(url, token, peer.localDescription?.sdp ?? "");
    if (response.status === 401 || response.status === 403) throw new ConnectionError("refused");
    if (response.status !== 201) throw new ConnectionError("failed");
    location = sessionUrl(response.location, url);
    await peer.setRemoteDescription({ type: "answer", sdp: response.answer });
    await waitForConnected(peer);
  } catch (error) {
    close();
    throw error instanceof ConnectionError ? error : new ConnectionError("failed");
  }

  peer.addEventListener("iceconnectionstatechange", () => {
    const state = peer.iceConnectionState;
    if (!closed && (state === "disconnected" || state === "failed")) events.onDropped();
  });
  return { close };
}
