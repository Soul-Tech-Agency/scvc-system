import { ConnectionError, type Connection, type ConnectionEvents } from "./connection";

export const ICE_CONNECT_TIMEOUT_MS = 5_000;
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
    const response = await fetch(url, {
      method: "POST",
      headers: { "Content-Type": "application/sdp", Authorization: `Bearer ${token}` },
      body: peer.localDescription?.sdp ?? "",
    });
    if (response.status === 401 || response.status === 403) throw new ConnectionError("refused");
    if (response.status !== 201) throw new ConnectionError("failed");
    const header = response.headers.get("Location");
    location = header ? new URL(header, url).toString() : null;
    await peer.setRemoteDescription({ type: "answer", sdp: await response.text() });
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
