# monitoring: the media server image and the field test

The record ADR 0033 D1, D14, and D15 (items 5 and 10) ask for, kept by DevOps (S1-I). The media server's Compose, MediaMTX config, and Caddy are in `deploy/media/`; the operator guide is `docs/deploy/media.md`.

## Pinned image

| Image | Tag | Digest (index) |
|---|---|---|
| `bluenviron/mediamtx` | `1.21.4-ffmpeg` | `sha256:1fa0abbefb6f181bf0da075c65a75505ee43bb9996e4a4b5fd30a4ab7dea01e6` |

MediaMTX v1.21.4 (MIT). The same digest is in `deploy/media/docker-compose.yml`; any upgrade repeats the check below and updates both.

## FFmpeg licence check (Q9, AC-54)

- **Run:** 2026-11-26, `docker run --rm --entrypoint ffmpeg bluenviron/mediamtx:1.21.4-ffmpeg@sha256:1fa0abbefb6f181bf0da075c65a75505ee43bb9996e4a4b5fd30a4ab7dea01e6 -hide_banner -buildconf` (linux/amd64).
- **FFmpeg:** 8.1.3, built with gcc 15.2.0 (Alpine 15.2.0): Alpine's FFmpeg package.
- **Verdict: accepted.** No `--enable-nonfree` line. The build has `--enable-gpl` and `--enable-version3` (GPL-3.0-or-later as a whole), which Q9 accepts: FFmpeg runs as a separate program on our own server, isn't linked into our code, and isn't distributed. Revisit if the system is ever installed on a customer's server (ADR D1).
- **Upgrades:** each new image repeats this check and reviews the CVEs of Alpine's FFmpeg package in that image (security review I1).

Full `configuration:` output:

```
--prefix=/usr
--disable-librtmp
--disable-lzma
--disable-static
--disable-stripping
--enable-avfilter
--enable-gpl
--enable-ladspa
--enable-libaom
--enable-libass
--enable-libbluray
--enable-libdav1d
--enable-libdrm
--enable-libdvdnav
--enable-libdvdread
--enable-libfontconfig
--enable-libfreetype
--enable-libfribidi
--enable-libharfbuzz
--enable-libjxl
--enable-libmp3lame
--enable-libopenmpt
--enable-libopus
--enable-libplacebo
--enable-libpulse
--enable-librav1e
--enable-librist
--enable-libshaderc
--enable-libsoxr
--enable-libsrt
--enable-libssh
--enable-libtheora
--enable-libv4l2
--enable-libvidstab
--enable-libvorbis
--enable-libvpx
--enable-libwebp
--enable-libx264
--enable-libx265
--enable-libxcb
--enable-libxml2
--enable-libxvid
--enable-libzimg
--enable-libzmq
--enable-lto=auto
--enable-lv2
--enable-openssl
--enable-pic
--enable-pthreads
--enable-shared
--enable-vaapi
--enable-vdpau
--enable-version3
--enable-vulkan
--optflags=-O3
--enable-libsvtav1
--enable-libvpl
```

## Field test (A9, Q7; ADR D15 item 5)

Not run yet: it happens on the media VPS with the real camera, before go-live, with the user's "pode aplicar". Fill in each line when it runs.

| Item | Result |
|---|---|
| Date, camera model and firmware | pending |
| URL form the camera accepts (query form; path form if it fails) | pending |
| H.265 over RTMP from the camera | pending |
| H.265 playback in Chrome, Edge, Safari (WebRTC and HLS) | pending |
| `MEDIA_H265_ENABLED` set to | pending |
| Extra stream at 512 kbps, no B-frames (Baseline/Main) | pending |
| Microphone off | pending |
| RTMPS supported by the firmware | pending |
| Remux cost per camera (CPU, RAM, latency; D15 item 4) | pending |
