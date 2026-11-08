# ICP-Brasil intermediate authorities (NF-e signature chain)

The NF-e signature verifier (`shared_kernel::nfe`, ADR 0018 Decision 2 step 9 and Amendment 1 M7) builds the path from a note's signing certificate to one of the roots in the parent folder (`../*.pem`) **only** through the certificates in this folder. The single certificate inside a note is only ever the leaf. These files are **not** used by the SEFAZ TLS client: `crates/fiscal/build.rs` embeds only `../*.pem` (it does not read sub-folders), so adding a file here never widens TLS trust.

`app` builds `shared_kernel::nfe::TrustAnchors::from_pem(roots, intermediates)` from `../*.pem` and `acs/*.pem` and must refuse to start when either list is empty or any file does not parse (ADR 0018 Amendment 1, H1).

## What is here

Every certificate from ITI's two official bundles (`ACcompactado.zip`, the ACs in force, and `ACcompactadox.zip`, which also holds expired and revoked-by-expiry ACs) that:
- is not self-signed (roots stay in the parent folder), and
- chains, with OpenSSL (`openssl verify -no_check_time -CAfile <the 5 roots> -untrusted <all ACs>`), to one of the 5 roots bundled in the parent folder.

Expired ACs are kept on purpose: an old note is verified at its own `dhEmi`, so its chain must still be buildable after the AC expired. No revocation is checked (no CRL, no OCSP; ADR 0018 Risk 2).

Left out, because they chain only to roots that are **not** in the parent folder: the ACs under Raiz v1 (2008-2021), v2 (2010-2023), v3, v4, v6, v7 and the first Raiz (2001-2011). A note whose chain ends in one of those roots verifies as `untrusted_chain` (the confirm-to-keep path). Adding those roots is an Architect decision (follow-up in the S0b report), because the parent folder also feeds the SEFAZ TLS trust.

All 179 files hold RSA 4096-bit keys and are signed with `sha512WithRSAEncryption`. The kernel test `the_bundled_icp_brasil_roots_and_intermediates_load_and_link` loads them all and reaches a root from every one with the verifier's own path building.

## Provenance

Downloaded on 2026-11-05 from the official ITI repository, listed at <https://www.gov.br/iti/pt-br/assuntos/repositorio/certificados-das-acs-da-icp-brasil-arquivo-unico-compactado>:

| File | SHA-256 | SHA-512 check |
|---|---|---|
| <https://acraiz.icpbrasil.gov.br/credenciadas/CertificadosAC-ICP-Brasil/ACcompactado.zip> | `8617ea8c102c7c8e21f08e28b4ff836a4dbcdaa46fcb097c814c779c1833d910` | matches `hashsha512.txt` |
| <https://acraiz.icpbrasil.gov.br/credenciadas/CertificadosAC-ICP-Brasil/ACcompactadox.zip> | `22da45a73673fcecbcbf7599a379208b1591365ff738fd81b8fe20c96eb3fa3f` | matches `hashsha512x.txt` |
| <https://acraiz.icpbrasil.gov.br/credenciadas/CertificadosAC-ICP-Brasil/hashsha512.txt> | `3fd2f74344648a56555fe63e03d1f829d70c7f53489f42a0138ffd5949bd2570` | |
| <https://acraiz.icpbrasil.gov.br/credenciadas/CertificadosAC-ICP-Brasil/hashsha512x.txt> | `d3815d58906c716b4df4ce9df30ee5956959763170f8a0e52134980718e344be` | |

The host's TLS certificate is issued by Let's Encrypt `YE1` and the server does not send that intermediate, so, as for the roots (see `../README.md`), the download ran with `curl --cacert` on a chain built by hand: `int-ye1.pem` and `root-ye-by-x2.pem` from <https://letsencrypt.org/certs/gen-y/>, verified with `openssl verify` against `ISRG Root X2` from the system store (`int-ye1.pem` SHA-256 `A2:37:2D:06:43:1E:97:16:36:5E:EE:D4:7E:C0:20:35:14:97:D1:82:FC:C0:38:E4:57:E5:81:68:A0:3C:AC:07`, identical to the AIA copy at `http://ye1.i.lencr.org/`). Both ZIPs matched the SHA-512 ITI publishes beside them; that hash sits on the same host, so it proves integrity, not authenticity.

Each file was converted to PEM if needed (`openssl x509 [-inform der] -out`), de-duplicated by SHA-256 fingerprint and named `<common name>-<first 8 hex of the fingerprint>.pem`. The two ZIPs hold 524 files and 328 distinct certificates; 179 of them are kept by the rule above.

## How to update

1. Download both ZIPs and both hash files as above; `sha512sum -c` must pass.
2. Rebuild this folder with the rule in "What is here" (chains to a bundled root, not self-signed).
3. Compare the fingerprints below with an independent download before trusting a new copy.
4. Run `cargo test -p shared_kernel --features nfe,nfe-testing`.

## Files (SHA-256 fingerprint of the DER certificate)

| File | Issuer | Not after | SHA-256 |
|---|---|---|---|
| `ac-a-digiforte-rfb-32fc6dc9.pem` | AC Secretaria da Receita Federal do Brasil v4 | Feb 20 18:43:45 2029 GMT | `32:FC:6D:C9:B7:4A:29:AB:AC:47:75:6A:2A:3C:23:A9:35:27:14:CD:8C:45:25:70:B8:AA:97:3D:64:0C:F0:4C` |
| `ac-a-r-a-certificacao-digital-v5-1df99eea.pem` | AC SOLUTI v5 | Mar  2 11:58:59 2029 GMT | `1D:F9:9E:EA:34:41:41:2A:79:07:86:FD:68:91:F9:30:3C:0A:CE:B7:E4:AD:5C:72:78:36:D3:E5:A9:FB:5A:5F` |
| `ac-acd-v5-65343be0.pem` | AC SOLUTI v5 | Mar  2 11:58:59 2029 GMT | `65:34:3B:E0:47:CF:DB:1D:84:CA:18:5C:D0:CC:97:A6:5B:B1:B5:39:72:4C:8F:28:D9:AE:D3:CB:82:DF:DF:8F` |
| `ac-br-rfb-g4-f834cba0.pem` | AC Secretaria da Receita Federal do Brasil v4 | Feb 20 17:29:07 2029 GMT | `F8:34:CB:A0:3D:07:BA:6C:65:CA:E4:09:8B:39:BA:60:1E:C2:0A:CC:AB:C4:39:B6:79:3D:F0:A0:31:9C:4F:02` |
| `ac-cacb-rfb-g2-6ec2d9ca.pem` | AC Secretaria da Receita Federal do Brasil v4 | Feb 20 18:43:23 2029 GMT | `6E:C2:D9:CA:0B:03:8E:99:F1:46:48:19:6D:83:68:FA:9E:DF:68:AE:F3:10:62:D7:79:B2:91:04:AF:3A:BE:89` |
| `ac-ccn-companhia-certificadora-nacional-v5-2974393f.pem` | AC SOLUTI v5 G2 | Mar  2 11:58:59 2029 GMT | `29:74:39:3F:55:33:DC:DB:56:AD:29:82:36:CE:08:BF:6A:84:22:85:7C:B7:D1:78:A9:5C:C4:D1:97:F5:98:17` |
| `ac-certbank-3639771e.pem` | AC VALID v5 | Jan 23 16:50:10 2029 GMT | `36:39:77:1E:7E:CD:0B:0B:57:9A:70:84:AD:43:20:2C:48:CF:B0:BD:D6:3D:33:E3:68:EE:21:3C:B6:14:83:DF` |
| `ac-certdata-brasil-92881524.pem` | AC VALID v5 | Feb 23 15:18:51 2028 GMT | `92:88:15:24:2A:A5:BA:03:24:F6:E9:69:A6:7C:AD:E0:23:38:8D:EC:FD:6C:9A:7A:40:18:09:0D:B7:E0:A7:0D` |
| `ac-certfacil-v5-bd7e29bd.pem` | AC SOLUTI v5 | Mar  2 11:58:59 2029 GMT | `BD:7E:29:BD:EC:FF:58:9B:D8:FB:F6:AB:2E:7B:67:AF:57:86:6C:B8:2E:4A:B6:5F:50:16:C7:3C:9B:7C:2D:78` |
| `ac-certifica-anapolis-v5-8d8dcc33.pem` | AC SOLUTI v5 | Mar  2 11:58:59 2029 GMT | `8D:8D:CC:33:D5:D2:21:33:63:9E:AD:B7:D2:4A:D5:C9:9D:D9:49:63:B1:6A:E5:2F:FD:7A:19:C9:AC:2E:9E:77` |
| `ac-certifica-anapolis-v5-g2-287f0464.pem` | AC SOLUTI v5 G2 | Mar  2 11:58:59 2029 GMT | `28:7F:04:64:80:09:58:71:B2:0C:71:4F:C4:BB:2A:E7:E6:FF:05:89:8C:76:DF:E6:31:E5:96:81:1B:FC:94:96` |
| `ac-certifica-minas-v5-f3da5730.pem` | AC SOLUTI v5 | Mar  2 11:58:59 2029 GMT | `F3:DA:57:30:9D:1D:96:6D:99:71:C6:7F:34:8D:56:98:4B:49:C6:8A:15:09:81:99:E2:1C:2A:D2:71:28:60:4A` |
| `ac-certipe-cd-f5dba493.pem` | AC SAFEWEB | Mar  2 12:00:58 2029 GMT | `F5:DB:A4:93:51:50:0B:1B:9B:4B:B8:E8:E6:13:05:7D:5E:6F:0B:BF:56:B5:EF:24:FA:E5:A1:1E:19:64:A4:05` |
| `ac-certisign-g7-94ebd763.pem` | Autoridade Certificadora Raiz Brasileira v5 | Mar  2 12:00:38 2029 GMT | `94:EB:D7:63:DC:D3:9A:85:87:48:D1:43:38:54:F7:D4:72:B1:DD:47:DD:D2:70:43:23:6F:83:80:2F:AA:F1:AB` |
| `ac-certisign-g8-ee933126.pem` | Autoridade Certificadora Raiz Brasileira v12 | Oct 22 12:00:24 2037 GMT | `EE:93:31:26:A9:D7:4F:F4:76:14:A4:1F:57:14:50:E6:39:74:8D:A2:A6:84:62:60:B4:C2:0C:17:C3:B0:26:1D` |
| `ac-certisign-icp-brasil-ssl-ev-g3-692f652f.pem` | Autoridade Certificadora Raiz Brasileira v10 | Jul  1 12:00:59 2032 GMT | `69:2F:65:2F:1F:B5:59:3A:17:01:28:4D:97:FC:84:7E:E5:BF:17:79:3C:1F:3E:B5:6D:B5:52:C5:AC:68:5B:32` |
| `ac-certisign-icp-brasil-ssl-ev-g4-1e36dcc2.pem` | Autoridade Certificadora Raiz Brasileira v10 | Jul  1 12:00:59 2032 GMT | `1E:36:DC:C2:8B:C6:FB:DB:23:D5:DF:49:E5:5C:FB:6B:27:E2:9D:99:CC:0D:55:52:26:C2:E1:E0:7B:83:8A:23` |
| `ac-certisign-icp-brasil-ssl-g2-55a489f6.pem` | Autoridade Certificadora Raiz Brasileira v10 | Jul  1 12:00:59 2032 GMT | `55:A4:89:F6:0F:78:5B:EB:E0:42:E9:9A:69:AC:8E:C3:3C:9F:17:37:4C:C4:B7:66:F6:04:CF:70:79:EA:09:BA` |
| `ac-certisign-icp-brasil-ssl-g5-c98b8c98.pem` | Autoridade Certificadora Raiz Brasileira v10 | Jul  1 12:00:59 2032 GMT | `C9:8B:8C:98:6C:6E:46:38:6F:B8:B1:19:0E:1C:99:3F:CD:71:C9:96:E3:0F:F1:10:ED:75:7F:B9:C5:6C:3E:7E` |
| `ac-certisign-jus-codesigning-g6-d3109d5b.pem` | Autoridade Certificadora da Justica v5 | Feb 20 19:23:53 2029 GMT | `D3:10:9D:5B:B1:CD:52:9C:D9:71:4B:AD:78:D1:64:03:1A:90:DD:9E:E3:95:C6:BB:8F:AB:53:1C:A5:19:94:D6` |
| `ac-certisign-jus-g5-c6e7eeb6.pem` | Autoridade Certificadora da Justica v5 | Feb 20 17:31:24 2029 GMT | `C6:E7:EE:B6:F3:E8:9B:69:02:05:F1:06:6C:25:7F:B7:14:D8:85:22:9F:F8:9E:C2:79:89:64:CA:8A:16:7B:80` |
| `ac-certisign-jus-g6-27d1643f.pem` | Autoridade Certificadora da Justica v5 | Feb 20 18:43:22 2029 GMT | `27:D1:64:3F:F9:7B:4E:80:B2:3F:FB:D7:CD:E7:21:77:F2:53:27:06:2B:7A:CA:C3:E9:09:3C:9F:53:00:58:68` |
| `ac-certisign-jus-g7-17d1d491.pem` | Autoridade Certificadora da Justica v6 | Oct 22 12:00:24 2037 GMT | `17:D1:D4:91:9E:3B:9D:3B:5D:80:B4:60:EA:76:9B:3C:3A:F4:2B:4E:96:E8:62:F1:A4:3D:31:6A:75:27:CD:7E` |
| `ac-certisign-jus-ssl-g6-acfafa86.pem` | Autoridade Certificadora da Justica v5 | Feb 20 19:18:05 2029 GMT | `AC:FA:FA:86:84:DE:4A:3D:F1:5E:5C:8F:35:B3:0F:4C:D5:D0:D9:99:C2:60:78:8C:E0:0F:2D:36:0E:F6:5A:BB` |
| `ac-certisign-multipla-codesigning-57bd58bc.pem` | AC Certisign G7 | Mar  1 03:00:00 2029 GMT | `57:BD:58:BC:A7:0F:91:1B:31:38:E5:E6:0D:8C:38:94:4C:94:0B:58:49:F2:4A:40:79:3C:7C:61:3E:8B:23:6B` |
| `ac-certisign-multipla-g7-044f059b.pem` | AC Certisign G7 | Mar  1 03:00:00 2029 GMT | `04:4F:05:9B:2D:16:23:20:BA:41:D1:B0:48:FA:D3:A8:F8:17:FC:41:44:4D:6E:C4:A8:B5:CD:D3:A5:7A:F3:7F` |
| `ac-certisign-multipla-g8-9c2299a2.pem` | AC Certisign G8 | Oct 21 02:00:00 2037 GMT | `9C:22:99:A2:7D:F4:5A:50:A7:D8:5D:FB:18:36:6E:19:9D:66:77:A6:6F:6A:27:47:60:29:BD:25:7E:0F:00:97` |
| `ac-certisign-multipla-ssl-307171d7.pem` | AC Certisign G7 | Mar  1 03:00:00 2029 GMT | `30:71:71:D7:BD:0F:C9:6B:9E:C6:B0:9D:CB:78:8B:21:E6:95:1C:E2:F0:91:1A:48:FA:DA:13:AB:7B:CC:B8:F4` |
| `ac-certisign-rfb-g5-e4c03634.pem` | AC Secretaria da Receita Federal do Brasil v4 | Feb 20 17:44:03 2029 GMT | `E4:C0:36:34:BF:B8:14:0A:EC:C3:8E:B8:71:25:E1:E9:4A:91:A5:43:8C:25:EB:3E:63:FE:2A:05:F9:C7:E5:4D` |
| `ac-certisign-spb-g6-66d2e620.pem` | AC Certisign G7 | Mar  1 03:00:00 2029 GMT | `66:D2:E6:20:6D:82:6C:BD:D4:C9:DC:AE:16:CB:FA:D2:02:31:B0:F6:B4:03:B4:0F:D6:02:9C:65:79:3C:8C:65` |
| `ac-certisign-tempo-g2-cc261d62.pem` | AC Certisign G7 | Mar  1 03:00:00 2029 GMT | `CC:26:1D:62:A2:4F:27:DA:25:CF:EA:4B:5A:78:58:6D:C8:A3:B6:5D:BB:37:A6:20:D9:CB:03:B3:4E:74:FC:6E` |
| `ac-certisign-tempo-g3-e51966d3.pem` | AC Certisign G8 | Oct 19 02:00:00 2037 GMT | `E5:19:66:D3:69:8B:F7:C9:F0:03:F1:79:07:89:B7:79:E6:70:66:1E:BB:1F:5B:5B:A2:18:FD:A3:E8:25:23:47` |
| `ac-certmais-cd-6dff7840.pem` | AC SAFEWEB | Mar  2 12:00:58 2029 GMT | `6D:FF:78:40:FD:52:9B:AA:06:C2:8D:89:99:AB:1D:74:D9:5C:D7:73:6A:2E:1D:FC:0E:93:5A:9B:11:E0:4B:09` |
| `ac-cndl-rfb-v3-64e78f49.pem` | AC Secretaria da Receita Federal do Brasil v4 | Feb 20 18:48:34 2029 GMT | `64:E7:8F:49:99:39:EA:D9:5A:F3:CA:BE:D9:53:ED:BA:0E:33:B2:D7:28:5E:18:31:E2:01:9C:E2:3F:3E:3B:20` |
| `ac-consulti-brasil-rfb-0c022fc1.pem` | AC Secretaria da Receita Federal do Brasil v4 | Feb 20 18:52:04 2029 GMT | `0C:02:2F:C1:37:1A:FA:B8:7F:8A:10:B6:F8:7D:50:F5:98:1C:54:87:CC:37:41:77:88:0A:21:53:6A:78:41:78` |
| `ac-consulti-rfb-01335ad9.pem` | AC Secretaria da Receita Federal do Brasil v4 | Feb 20 14:53:01 2029 GMT | `01:33:5A:D9:A0:F1:70:19:88:F7:2E:0E:E9:3B:00:11:32:95:98:56:A1:42:3F:87:2B:75:3C:68:46:0D:AB:50` |
| `ac-digisec-v5-e4f8c838.pem` | AC SOLUTI v5 G2 | Mar  2 11:58:59 2029 GMT | `E4:F8:C8:38:3E:C5:C8:25:35:DA:99:1F:0A:01:45:98:84:01:20:1E:90:71:16:23:8E:D2:3F:C2:B1:CC:37:E4` |
| `ac-digital-mais-6d41e319.pem` | Autoridade Certificadora Raiz Brasileira v5 | Mar  2 12:00:32 2029 GMT | `6D:41:E3:19:3B:43:27:65:CD:6F:0C:40:BE:DB:BF:16:ED:55:0A:B3:DF:18:C5:1A:8A:A1:1D:57:7E:E2:EE:F6` |
| `ac-digital-multipla-g1-a58e0855.pem` | AC DIGITAL MAIS | Mar  1 12:00:30 2029 GMT | `A5:8E:08:55:98:27:DA:86:07:C4:44:87:95:30:AC:0C:D1:EF:D5:1E:89:ED:18:86:2F:D4:A1:F1:42:2A:5E:AE` |
| `ac-digitalsign-acp-g2-cc7c4679.pem` | Autoridade Certificadora Raiz Brasileira v5 | Mar  2 12:00:14 2029 GMT | `CC:7C:46:79:33:F0:DD:B6:F9:4E:86:9D:10:D0:2C:EC:3E:DC:DE:55:EE:A5:BF:97:0D:96:9B:06:75:55:F8:70` |
| `ac-digitalsign-acp-g3-e9c0c998.pem` | Autoridade Certificadora Raiz Brasileira v12 | Oct 22 12:00:24 2037 GMT | `E9:C0:C9:98:E3:2C:E0:BA:E7:81:69:8D:FD:6B:72:F6:97:00:A0:AA:0F:DF:97:89:B3:53:D0:BF:97:EF:54:72` |
| `ac-digitalsign-g2-04265991.pem` | AC DIGITALSIGN ACP G2 | Mar  2 12:00:14 2029 GMT | `04:26:59:91:D4:0B:9F:E9:40:D4:E0:80:CE:B5:55:17:0C:37:D3:31:DC:F8:09:3B:FD:5C:EE:5E:14:D9:ED:B9` |
| `ac-digitalsign-g3-88b3c1b2.pem` | AC DIGITALSIGN ACP G3 | Oct 22 12:00:24 2037 GMT | `88:B3:C1:B2:C2:63:71:D0:07:71:37:40:EF:47:35:FB:05:06:9A:FF:2F:1B:BF:90:A0:D2:21:99:78:C7:23:7D` |
| `ac-digitalsign-rfb-g2-7cfaf77a.pem` | AC Secretaria da Receita Federal do Brasil v4 | Feb 20 14:32:51 2029 GMT | `7C:FA:F7:7A:82:F5:20:7D:ED:3B:12:E2:46:25:DD:2C:20:AA:16:36:06:C1:3E:E9:31:67:B7:5D:30:EB:D0:A7` |
| `ac-digitalsign-rfb-g3-e5afdcc6.pem` | AC Secretaria da Receita Federal do Brasil v4 | Feb 20 14:02:58 2029 GMT | `E5:AF:DC:C6:30:EF:00:42:D6:FA:93:52:4D:3A:46:78:D5:9C:08:CA:EF:EE:0C:55:FE:23:E1:71:84:90:28:FB` |
| `ac-doccloud-rfb-v2-422001f7.pem` | AC Secretaria da Receita Federal do Brasil v4 | Feb 20 18:04:48 2029 GMT | `42:20:01:F7:72:CC:9D:6E:6C:C5:FE:00:35:F2:77:99:77:D5:D9:9C:0C:E1:58:57:E5:2D:B7:C9:2D:3D:C3:6F` |
| `ac-egba-multipla-g2-26a242f8.pem` | AC Certisign G7 | Mar  1 03:00:00 2029 GMT | `26:A2:42:F8:D1:D4:B5:6F:47:48:1D:75:01:A6:AA:FC:15:1C:26:22:04:89:5D:C0:8D:A2:DA:A8:9B:C8:93:3F` |
| `ac-egba-rfb-fffd61fb.pem` | AC Secretaria da Receita Federal do Brasil v4 | Feb 20 13:23:00 2029 GMT | `FF:FD:61:FB:8C:91:52:65:08:BA:37:10:17:64:EE:9D:78:22:AB:67:79:5B:FC:AB:2F:41:05:85:19:5C:63:49` |
| `ac-fcdl-sc-v5-20755aa3.pem` | AC SOLUTI v5 | Mar  2 11:58:59 2029 GMT | `20:75:5A:A3:6E:D5:86:DE:60:DA:09:01:41:01:EB:58:9B:C1:B1:CE:4A:E7:27:87:82:BE:97:83:0F:23:67:2F` |
| `ac-fcdl-sc-v5-g2-8e8f60fd.pem` | AC SOLUTI v5 G2 | Mar  2 11:58:59 2029 GMT | `8E:8F:60:FD:42:0F:C0:38:59:CD:0D:13:4E:8C:FD:EF:5B:87:1F:71:E1:16:15:AF:22:59:2B:F8:DC:A2:5F:D2` |
| `ac-fenacor-rfb-4cc84759.pem` | AC Secretaria da Receita Federal do Brasil v4 | Feb 20 18:10:15 2029 GMT | `4C:C8:47:59:49:70:92:51:FB:91:AE:9F:C9:48:63:E3:5B:12:2D:CE:A3:67:0D:19:25:7C:9B:2D:9E:0C:B8:BF` |
| `ac-imprensa-oficial-sp-rfb-g5-161b1385.pem` | AC Secretaria da Receita Federal do Brasil v4 | Feb 20 17:01:06 2029 GMT | `16:1B:13:85:1D:3B:52:24:D6:F0:01:C9:09:53:95:05:83:06:81:38:48:85:E2:F5:C1:AF:6A:41:05:00:E4:92` |
| `ac-imprensa-oficial-sp-rfb-ssl-801a159d.pem` | AC Secretaria da Receita Federal do Brasil v4 | Feb 20 18:49:30 2029 GMT | `80:1A:15:9D:4E:71:71:34:E2:2C:9B:53:EF:AC:69:02:BD:75:05:8A:B5:C0:BB:F2:B4:A7:28:2F:82:54:43:93` |
| `ac-infoco-digital-v5-e5c7e6d5.pem` | AC SOLUTI v5 | Mar  2 11:58:59 2029 GMT | `E5:C7:E6:D5:59:AD:25:AD:BC:66:DA:EC:A7:E9:D9:7B:BD:D5:D8:AC:BB:02:1A:45:5B:27:B4:03:3F:79:FF:FB` |
| `ac-instituto-fenacon-g3-3743253d.pem` | AC Certisign G7 | Mar  1 03:00:00 2029 GMT | `37:43:25:3D:35:AE:0A:0A:84:BA:BC:A0:6C:A0:B4:D3:C2:A7:E4:2D:2F:8C:F0:70:FC:6C:21:94:E2:C0:AC:97` |
| `ac-instituto-fenacon-g4-56658d1e.pem` | AC Certisign G7 | Mar  1 03:00:00 2029 GMT | `56:65:8D:1E:25:F2:1F:EC:B8:3D:4C:49:2A:73:46:31:38:BF:C6:DE:15:26:98:A4:34:63:8B:2E:68:A8:11:51` |
| `ac-instituto-fenacon-rfb-g3-c747659d.pem` | AC Secretaria da Receita Federal do Brasil v4 | Feb 20 17:29:42 2029 GMT | `C7:47:65:9D:BC:EF:CD:CE:3A:1C:B6:B6:3E:AD:06:5C:EB:1B:EA:F7:C0:A2:00:81:D0:A1:BD:88:5A:DA:C6:34` |
| `ac-intercert-v5-bd567bb5.pem` | AC SOLUTI v5 | Mar  2 11:58:59 2029 GMT | `BD:56:7B:B5:AB:D0:82:F0:4D:1F:BA:FE:0F:AC:C8:F1:41:34:56:31:F9:9E:6C:F5:37:D4:FF:7F:B2:72:7D:77` |
| `ac-link-cd-2b06a3fd.pem` | AC SAFEWEB | Mar  2 12:00:58 2029 GMT | `2B:06:A3:FD:AE:08:AB:16:63:69:9D:2E:5B:31:79:6F:37:66:71:10:BC:E7:65:DF:08:DF:18:D0:36:75:19:4E` |
| `ac-link-rfb-v2-2118d007.pem` | AC Secretaria da Receita Federal do Brasil v4 | Feb 20 12:00:04 2029 GMT | `21:18:D0:07:10:95:98:02:3F:9C:DC:7D:CA:CA:BF:4E:5F:4A:7B:A7:D8:D8:A0:01:18:F5:88:98:9C:8F:30:BA` |
| `ac-maximus-tecnologia-e-eventos-v5-3c56109e.pem` | AC SOLUTI v5 | Mar  2 11:58:59 2029 GMT | `3C:56:10:9E:34:DA:5E:47:35:59:E2:6F:2D:C9:DB:4B:39:6E:79:CA:15:07:C3:99:4D:10:03:4F:62:9C:59:D5` |
| `ac-maximus-tecnologia-e-eventos-v5-g2-d7c45063.pem` | AC SOLUTI v5 G2 | Mar  2 11:58:59 2029 GMT | `D7:C4:50:63:3D:FE:0A:A9:BE:40:93:9C:8F:C8:3B:CE:F9:AD:B1:81:B1:82:BE:73:C9:25:E7:83:BF:B7:91:9B` |
| `ac-mult-v5-6df1ab75.pem` | AC SOLUTI v5 | Mar  2 11:58:59 2029 GMT | `6D:F1:AB:75:9E:E5:95:8C:F1:0E:7F:D3:22:55:A9:D0:F5:42:9A:00:40:B9:3D:83:10:DD:49:D5:5D:71:D4:B4` |
| `ac-notarial-rfb-g4-a9b2f646.pem` | AC Secretaria da Receita Federal do Brasil v4 | Feb 20 17:21:30 2029 GMT | `A9:B2:F6:46:7E:E2:D7:78:C6:F6:4D:2C:E5:9A:41:66:A5:D2:64:30:21:73:E2:23:40:ED:0A:A0:4F:E1:96:7E` |
| `ac-oab-g3-336978ed.pem` | AC Certisign G7 | Mar  1 03:00:00 2029 GMT | `33:69:78:ED:70:47:0D:51:CD:65:CA:23:0A:86:80:54:16:71:C6:D7:18:6A:63:02:55:F0:68:E7:A9:E7:1E:11` |
| `ac-oab-g4-c88f8369.pem` | AC Certisign G8 | Oct 22 02:00:00 2037 GMT | `C8:8F:83:69:AE:A9:BC:F3:DF:32:2A:95:90:AD:3B:FF:1B:D0:95:0D:C0:B1:B3:2D:51:4D:D3:47:51:BE:5F:A2` |
| `ac-online-brasil-v5-37ba00eb.pem` | AC VALID v5 | Mar  1 18:12:42 2029 GMT | `37:BA:00:EB:86:6E:D4:97:26:DC:31:79:8E:D4:52:EC:58:C1:4E:A6:E9:92:D7:46:B7:28:A2:E2:EF:9D:E2:75` |
| `ac-online-rfb-v5-778dd0ef.pem` | AC Secretaria da Receita Federal do Brasil v4 | Feb 20 17:25:11 2029 GMT | `77:8D:D0:EF:72:7E:DB:74:AE:90:D0:61:2F:A9:1B:10:9F:42:F9:75:2F:AB:A2:CA:65:4A:4D:CA:12:42:1E:5D` |
| `ac-petrobras-g4-9357e76a.pem` | AC Certisign G7 | Mar 10 03:00:00 2022 GMT | `93:57:E7:6A:85:8F:DD:E3:44:CF:20:58:C2:0E:72:F3:6D:69:5E:95:5F:19:62:C3:07:FC:0B:9A:97:AA:3B:6F` |
| `ac-prime-v5-3fd6429b.pem` | AC SOLUTI v5 | Mar  2 11:58:59 2029 GMT | `3F:D6:42:9B:82:03:0B:1E:AE:FA:CB:E7:C8:77:E0:0A:27:44:39:D9:21:E7:E3:E0:17:F5:9A:85:37:5B:98:92` |
| `ac-prodemge-g4-686a130b.pem` | AC Certisign G7 | Mar  1 03:00:00 2029 GMT | `68:6A:13:0B:BB:94:4F:E0:39:35:34:2D:FA:22:CC:AB:DD:39:FD:CB:6A:87:29:73:FC:7E:20:D2:87:67:EB:D2` |
| `ac-prodemge-rfb-424f89ec.pem` | AC Secretaria da Receita Federal do Brasil v4 | Feb 20 17:12:06 2029 GMT | `42:4F:89:EC:C1:58:75:7D:5B:F2:25:B1:20:46:64:11:BE:AC:46:31:12:33:4C:D1:33:C8:05:24:FB:21:8D:BA` |
| `ac-prodemge-rfb-g4-30a997c1.pem` | AC Secretaria da Receita Federal do Brasil v4 | Feb 20 17:19:03 2029 GMT | `30:A9:97:C1:93:A1:3B:3B:FC:51:05:3C:B2:55:94:8B:E7:07:B7:FA:1E:DE:95:68:E3:2C:8D:F1:D9:C4:7D:E9` |
| `ac-prodesp-rfb-v1-48e7841b.pem` | AC Secretaria da Receita Federal do Brasil v4 | Feb 20 18:43:42 2029 GMT | `48:E7:84:1B:AF:13:29:AF:DF:1A:83:D8:82:2E:C1:2F:A4:DE:E4:3D:A1:38:CF:AD:B3:C5:6C:B2:9C:7D:1B:3F` |
| `ac-prodesp-sp-6fa0127b.pem` | Autoridade Certificadora Raiz Brasileira v5 | Mar  2 12:00:49 2029 GMT | `6F:A0:12:7B:16:B5:6D:93:D9:04:1D:A7:40:84:EC:84:FB:6A:13:24:EE:E5:B8:CD:C4:58:8B:02:0F:64:24:82` |
| `ac-prodesp-sp-ssl-740c4d30.pem` | Autoridade Certificadora Raiz Brasileira v10 | Jul  1 12:00:59 2032 GMT | `74:0C:4D:30:73:19:3A:A6:1B:5F:D2:29:6E:E9:C9:07:78:42:AC:08:48:69:62:B9:8C:4E:3C:63:13:26:22:AA` |
| `ac-prodesp-v1-641da20e.pem` | AC PRODESP SP | Mar  2 12:00:49 2029 GMT | `64:1D:A2:0E:04:2A:0F:0F:DF:83:F7:45:27:39:DC:47:14:32:D3:FA:41:7F:41:0E:B2:E7:8F:1E:31:03:E6:45` |
| `ac-qualitycert-v5-5acb552f.pem` | AC SOLUTI v5 | Mar  2 11:58:59 2029 GMT | `5A:CB:55:2F:0D:20:88:D1:2A:EF:1C:E3:FB:4E:E9:B9:FA:98:BA:C0:7C:A0:20:62:46:58:58:41:C9:97:A0:90` |
| `ac-rede-brasil-v5-465f8a6d.pem` | AC SOLUTI v5 | Mar  2 11:58:59 2029 GMT | `46:5F:8A:6D:02:74:23:B1:54:6C:C6:86:72:8A:1D:35:48:60:E4:CE:2A:8D:42:2A:45:2F:98:DF:3C:47:F7:EE` |
| `ac-rede-brasil-v5-g2-ee93335f.pem` | AC SOLUTI v5 G2 | Mar  2 11:58:59 2029 GMT | `EE:93:33:5F:03:D5:98:90:DA:91:7B:36:4E:A9:05:A7:7C:E1:CB:F3:6C:8D:43:DA:48:B7:AD:B5:6E:5E:C6:4E` |
| `ac-rede-ideia-cd-811ef0a4.pem` | AC SAFEWEB | Mar  2 12:00:58 2029 GMT | `81:1E:F0:A4:D2:37:FC:C3:8F:9B:A4:F3:7D:CA:35:F8:EA:8F:1E:F0:0B:DB:71:1D:1B:90:AC:AA:52:6C:E5:CF` |
| `ac-rede-ideia-rfb-b5c8c963.pem` | AC Secretaria da Receita Federal do Brasil v4 | Feb 20 12:33:15 2029 GMT | `B5:C8:C9:63:B2:AC:D8:46:41:24:AC:D1:89:E1:3E:D8:F4:94:83:FA:DD:C0:92:6E:B4:69:D0:71:83:26:A5:E4` |
| `ac-safetech-cd-68ee66d3.pem` | AC SAFEWEB | Mar  2 12:00:58 2029 GMT | `68:EE:66:D3:64:05:06:32:82:1F:DE:5A:82:65:66:4F:ED:B1:80:BA:A6:5B:0B:E0:C1:BC:97:4C:AB:BF:6F:94` |
| `ac-safetech-rfb-v5-4c0edc7e.pem` | AC Secretaria da Receita Federal do Brasil v4 | Feb 20 18:42:10 2029 GMT | `4C:0E:DC:7E:60:2D:CB:31:69:82:D7:F8:25:14:CA:17:53:2E:50:58:28:5C:37:47:43:41:DA:42:1D:F4:04:5C` |
| `ac-safeweb-41aee78e.pem` | Autoridade Certificadora Raiz Brasileira v5 | Mar  2 12:00:58 2029 GMT | `41:AE:E7:8E:09:ED:33:ED:83:8F:74:32:49:3F:D6:BD:34:08:EE:B8:F2:C0:B3:7D:AB:F0:5B:23:10:02:5F:03` |
| `ac-safeweb-cd-3133e61b.pem` | AC SAFEWEB | Mar  2 12:00:58 2029 GMT | `31:33:E6:1B:8B:1C:A0:60:7D:C3:23:DD:62:B2:D7:2B:AE:11:4C:8D:AE:14:7D:F4:B4:00:35:42:E9:F0:1A:44` |
| `ac-safeweb-cd-v12-12764307.pem` | AC Safeweb v12 | Oct 22 12:00:18 2037 GMT | `12:76:43:07:14:5D:35:B9:B4:9A:58:84:07:36:49:70:29:DE:B4:BC:46:D8:7A:FE:03:26:76:4B:C3:81:0B:F0` |
| `ac-safeweb-rfb-v5-7b3a4be4.pem` | AC Secretaria da Receita Federal do Brasil v4 | Feb 20 17:12:26 2029 GMT | `7B:3A:4B:E4:34:DC:CF:B1:90:09:D4:83:51:04:A0:52:A8:AB:64:85:01:45:A4:8C:62:57:84:E8:21:E0:53:EA` |
| `ac-safeweb-timestamping-ad078830.pem` | AC SAFEWEB | Mar  2 12:00:58 2029 GMT | `AD:07:88:30:64:36:E9:57:24:98:05:83:C8:10:AD:11:2A:1A:8E:F0:F0:48:A5:74:05:9B:79:A9:8F:A1:DD:B2` |
| `ac-safeweb-v12-0a5615dc.pem` | Autoridade Certificadora Raiz Brasileira v12 | Oct 22 12:00:18 2037 GMT | `0A:56:15:DC:38:9A:CF:39:D1:CB:32:A0:34:DD:43:0C:4E:BE:65:FE:18:73:FA:AC:9C:E8:85:7F:9D:4F:24:7D` |
| `ac-secretaria-da-receita-federal-do-brasil-v4-2c7a8ad7.pem` | Autoridade Certificadora Raiz Brasileira v5 | Mar  2 12:00:04 2029 GMT | `2C:7A:8A:D7:54:58:F7:E2:FE:8D:7F:78:84:A5:85:12:7E:4F:24:2B:D5:C3:EB:EA:49:9D:AC:B6:30:31:5E:21` |
| `ac-secretaria-da-receita-federal-do-brasil-v5-c9bd3a44.pem` | Autoridade Certificadora Raiz Brasileira v12 | Oct 22 12:00:24 2037 GMT | `C9:BD:3A:44:14:86:A6:20:7D:21:09:EE:12:D2:4E:02:B0:E9:09:F8:C2:DE:B7:09:01:4A:2F:03:F2:F3:2E:49` |
| `ac-segura-id-v5-ed64b839.pem` | AC SOLUTI v5 G2 | Mar  2 11:58:59 2029 GMT | `ED:64:B8:39:02:B2:28:63:01:14:3C:D2:C3:3A:19:D5:3F:F5:8D:4F:CA:13:75:CE:BC:29:F6:80:9C:BA:4A:6A` |
| `ac-sempre-cd-408eb489.pem` | AC SAFEWEB | Mar  2 12:00:58 2029 GMT | `40:8E:B4:89:82:30:1B:89:60:88:26:63:3B:3D:53:09:75:FA:66:21:E2:DC:C7:7E:3D:83:8E:E0:19:7D:D3:EA` |
| `ac-sempre-rfb-v2-3f7be6ed.pem` | AC Secretaria da Receita Federal do Brasil v4 | Feb 20 18:16:22 2029 GMT | `3F:7B:E6:ED:58:80:BE:90:A9:75:02:27:3F:56:44:56:B0:A6:C9:50:47:E8:EA:DA:87:A1:B2:E9:F2:78:3D:A0` |
| `ac-senha-digital-brasil-7d59e874.pem` | AC VALID v5 | Nov 10 12:00:13 2028 GMT | `7D:59:E8:74:FA:AD:85:48:B7:AB:46:58:DB:01:E8:5D:82:01:C9:DB:31:69:DC:B2:F9:8D:39:E8:13:7D:2D:B6` |
| `ac-serasa-jus-v5-46141cf3.pem` | Autoridade Certificadora da Justica v5 | Feb 20 17:59:39 2029 GMT | `46:14:1C:F3:A9:11:75:43:0B:44:F3:36:A8:37:EE:E3:8A:14:2B:53:15:A7:4D:CE:4D:13:18:4E:9F:AE:12:55` |
| `ac-serasa-rfb-v5-c210da2f.pem` | AC Secretaria da Receita Federal do Brasil v4 | Feb  2 18:11:56 2029 GMT | `C2:10:DA:2F:DD:80:04:DD:AC:DF:05:02:D1:BF:B3:BA:EF:BC:CB:05:59:09:63:5A:2F:97:4A:AE:5E:18:32:DA` |
| `ac-serpro-jus-v5-a9c0a24d.pem` | Autoridade Certificadora da Justica v5 | Feb 20 13:43:37 2029 GMT | `A9:C0:A2:4D:69:27:35:DF:DD:4C:1C:6D:8E:1C:AC:CA:B3:01:93:38:89:A9:88:8A:F2:83:F9:F0:C6:51:D0:AD` |
| `ac-serpro-jus-v5-da087662.pem` | Autoridade Certificadora da Justica v5 | Feb 20 17:46:00 2029 GMT | `DA:08:76:62:0F:22:5C:31:10:17:77:B8:20:6A:50:E0:2D:5B:33:C1:16:EC:43:6A:FF:3E:B2:41:0C:87:E2:DF` |
| `ac-sic-brasil-cea3dcc4.pem` | AC VALID v5 | Mar  1 14:57:34 2029 GMT | `CE:A3:DC:C4:25:B7:66:BF:DD:F6:51:D9:BE:BE:95:0B:7B:A1:29:B1:43:E6:6D:AA:87:88:5F:18:61:1D:42:49` |
| `ac-sic-rfb-80e5bdc5.pem` | AC Secretaria da Receita Federal do Brasil v4 | Feb 20 18:19:28 2029 GMT | `80:E5:BD:C5:EA:02:D0:66:09:8A:6A:94:AC:BF:29:86:84:31:00:6E:0B:FC:6F:32:D6:00:CD:BB:0A:44:F9:72` |
| `ac-sig-brasil-81f0890d.pem` | AC VALID v5 | Jul 28 15:22:57 2027 GMT | `81:F0:89:0D:C4:C0:61:55:C8:73:6A:7E:59:9E:C1:A0:70:E2:CE:FC:16:1D:46:ED:5A:0A:F6:FF:F6:A3:20:CD` |
| `ac-sincor-g4-6117c398.pem` | AC Certisign G7 | Mar  1 03:00:00 2029 GMT | `61:17:C3:98:81:68:08:95:53:1A:25:A5:08:4B:E1:86:1C:F2:7D:3A:CA:43:76:7D:EA:89:16:68:5A:03:61:13` |
| `ac-sincor-g5-afb07a26.pem` | AC Certisign G8 | Oct 22 02:00:00 2037 GMT | `AF:B0:7A:26:38:9B:12:50:1C:78:E9:0C:CC:53:93:D8:EB:0F:D9:E9:E9:E6:64:E4:93:32:9B:2A:89:FE:84:E4` |
| `ac-sincor-rfb-g5-066cacab.pem` | AC Secretaria da Receita Federal do Brasil v4 | Feb 20 17:36:17 2029 GMT | `06:6C:AC:AB:9F:CC:FB:26:E7:FD:8D:1A:D2:0A:0F:2D:1A:7C:0C:7F:73:B3:B3:8D:FB:F1:7E:DB:E5:7D:2F:6F` |
| `ac-sincor-rio-rfb-g2-99ad65f6.pem` | AC Secretaria da Receita Federal do Brasil v4 | Feb 20 18:23:01 2029 GMT | `99:AD:65:F6:E9:2B:83:0F:4A:B8:78:CF:6D:6D:D4:9C:A2:8B:2B:E0:DC:D9:E4:30:02:0C:40:54:DC:68:93:57` |
| `ac-solucao-digital-multipla-34923090.pem` | AC SyngularID | Feb 27 23:59:59 2029 GMT | `34:92:30:90:88:1C:8E:9C:4D:59:DA:F7:CA:C2:EB:36:F4:2B:AC:68:69:0F:90:84:7B:28:E0:DA:05:66:0F:BE` |
| `ac-soluti-cs-ev-057cd2c0.pem` | Autoridade Certificadora Raiz Brasileira v11 | Jul  1 12:00:18 2032 GMT | `05:7C:D2:C0:18:F6:65:9D:20:D3:40:20:BC:48:86:7C:B1:96:9A:59:4D:B9:62:F9:36:79:0F:02:2D:A4:79:E2` |
| `ac-soluti-jus-codesigning-v5-558754e7.pem` | Autoridade Certificadora da Justica v5 | Feb 20 18:51:10 2029 GMT | `55:87:54:E7:5F:E9:98:FA:E1:7F:A5:41:E3:54:56:D0:CE:5E:64:10:9E:CB:04:D1:E6:75:DE:79:19:DD:5F:4C` |
| `ac-soluti-jus-ssl-v5-4f41fb87.pem` | Autoridade Certificadora da Justica v5 | Feb 20 19:04:05 2029 GMT | `4F:41:FB:87:AB:2A:BA:36:AD:13:84:3A:5F:59:25:8B:6C:9B:A6:8B:03:9E:FC:78:09:C0:59:16:12:64:AD:0D` |
| `ac-soluti-jus-v5-643a6952.pem` | Autoridade Certificadora da Justica v5 | Feb 20 19:12:05 2029 GMT | `64:3A:69:52:83:8D:2A:B3:49:63:FF:D1:20:92:3F:01:CE:3F:5D:FE:32:2E:26:09:6D:81:20:40:81:9A:B5:4F` |
| `ac-soluti-jus-v6-b1f9f3b1.pem` | Autoridade Certificadora da Justica v6 | Oct 21 14:00:00 2037 GMT | `B1:F9:F3:B1:86:62:DE:9B:A9:5A:BA:28:B5:6D:57:E7:15:DB:74:04:70:CF:48:60:AE:19:6D:B2:55:0A:40:9A` |
| `ac-soluti-multipla-timestamping-v5-46decfc8.pem` | AC SOLUTI v5 G2 | Mar  2 11:58:59 2029 GMT | `46:DE:CF:C8:C1:3D:81:0F:4E:9E:2C:52:37:09:61:A6:CF:F9:58:25:2A:60:38:2A:02:8F:F0:09:DC:B0:19:79` |
| `ac-soluti-multipla-v5-c2a4dec2.pem` | AC SOLUTI v5 | Mar  2 11:58:59 2029 GMT | `C2:A4:DE:C2:25:FB:2C:94:0C:A5:46:5A:AB:D6:74:2B:9D:E9:46:6C:25:30:F0:69:AC:D0:6D:24:85:2D:7A:4E` |
| `ac-soluti-multipla-v5-g2-bbdc7e24.pem` | AC SOLUTI v5 G2 | Mar  2 11:58:59 2029 GMT | `BB:DC:7E:24:CE:9A:6F:0E:F7:F6:39:47:D4:68:31:82:95:31:DF:73:E7:1C:B3:DF:4B:94:DE:AE:CD:F2:96:2F` |
| `ac-soluti-rfb-v5-f2b90985.pem` | AC Secretaria da Receita Federal do Brasil v4 | Feb 20 17:22:39 2029 GMT | `F2:B9:09:85:D0:BB:90:5D:7B:FB:EA:EA:84:EE:DC:DA:5B:8A:68:17:ED:8B:2C:FC:F5:28:44:3C:31:FC:5A:F9` |
| `ac-soluti-spb-v5-f817e14d.pem` | AC SOLUTI v5 | Mar  2 11:58:59 2029 GMT | `F8:17:E1:4D:53:5A:6B:31:E8:38:BB:B3:3D:78:C0:9A:7E:38:43:4D:C6:F9:65:1A:55:80:84:22:EE:81:AB:00` |
| `ac-soluti-ssl-ev-g2-86065390.pem` | Autoridade Certificadora Raiz Brasileira v10 | Jul  1 12:00:25 2032 GMT | `86:06:53:90:37:B8:FF:9D:1E:B2:E8:83:13:12:CB:C6:67:C8:24:E9:E5:AA:2D:BB:32:61:72:44:6F:44:1E:27` |
| `ac-soluti-ssl-ev-g3-541514cc.pem` | Autoridade Certificadora Raiz Brasileira v10 | Jul  1 12:00:59 2032 GMT | `54:15:14:CC:32:89:19:0F:C5:C1:8F:FB:44:87:A1:50:43:FF:CB:F1:14:CB:30:24:C5:2E:70:95:36:58:9C:4D` |
| `ac-soluti-ssl-ev-g4-8e30f7f0.pem` | Autoridade Certificadora Raiz Brasileira v10 | Jul  1 12:00:59 2032 GMT | `8E:30:F7:F0:B6:78:CA:14:40:A9:4A:5B:E4:16:BE:D9:AE:5A:FF:7F:0F:2E:08:D4:BB:E2:8A:F2:C8:EB:86:60` |
| `ac-soluti-v12-297371bf.pem` | Autoridade Certificadora Raiz Brasileira v12 | Oct 22 12:00:24 2037 GMT | `29:73:71:BF:F1:59:4C:21:07:91:D6:B3:6D:0C:6F:75:AF:BC:11:B8:8B:BE:4B:63:46:5D:0E:97:D0:06:DA:19` |
| `ac-soluti-v5-86d45836.pem` | Autoridade Certificadora Raiz Brasileira v5 | Mar  2 12:00:20 2029 GMT | `86:D4:58:36:5C:FA:BF:FA:E4:54:2A:B9:8B:99:39:0F:51:9E:C9:D8:31:81:2B:53:00:45:C4:12:AE:6E:B5:B6` |
| `ac-soluti-v5-g2-64251154.pem` | Autoridade Certificadora Raiz Brasileira v5 | Mar  2 12:00:06 2029 GMT | `64:25:11:54:9B:34:ED:B2:F5:06:2A:97:07:A1:C5:45:48:A4:D1:E0:C3:24:8B:39:C5:6C:BC:A1:53:70:8B:64` |
| `ac-syngularid-c7a8c891.pem` | Autoridade Certificadora Raiz Brasileira v5 | Mar  2 12:00:21 2029 GMT | `C7:A8:C8:91:43:1D:F2:1D:86:2B:1C:E6:26:19:04:51:E9:6A:B8:31:38:45:5C:8D:FA:EE:E3:4A:8B:4B:3D:B1` |
| `ac-syngularid-multipla-80286f92.pem` | AC SyngularID | Mar  1 23:59:59 2029 GMT | `80:28:6F:92:4A:F5:78:F8:A9:79:2A:41:AB:99:EE:8A:51:53:A3:10:44:08:96:B2:6A:07:A7:75:A2:0D:DB:53` |
| `ac-syngularid-multipla-a8926532.pem` | AC SyngularID | Mar  1 23:59:59 2029 GMT | `A8:92:65:32:13:6F:0A:26:71:BA:0C:15:CE:DB:7A:76:8A:13:69:90:FC:14:17:4B:F1:5B:15:D0:28:60:50:56` |
| `ac-syngularid-multipla-v12-543b8b0a.pem` | AC SyngularID v12 | Oct 21 23:59:59 2037 GMT | `54:3B:8B:0A:B4:42:BF:00:99:9D:B6:44:B1:4A:79:3B:4D:C3:D6:74:9F:E1:48:8F:46:2A:08:90:4C:76:37:D5` |
| `ac-syngularid-v12-5bc816b2.pem` | Autoridade Certificadora Raiz Brasileira v12 | Oct 22 12:00:24 2037 GMT | `5B:C8:16:B2:52:FD:71:CD:E9:2F:B1:77:35:6D:2C:EF:B3:EE:82:A7:AB:97:7E:5A:55:E6:96:AA:59:CC:EF:90` |
| `ac-valid-brasil-codesigning-a5f034e2.pem` | AC VALID v5 | Mar  1 16:24:33 2029 GMT | `A5:F0:34:E2:B8:4C:10:F9:D5:75:55:98:4F:8A:22:57:1F:D0:1B:03:2D:7B:CE:6E:D6:D2:C8:5E:46:09:43:84` |
| `ac-valid-brasil-ssl-d99aca78.pem` | AC VALID v5 | Mar  1 16:30:14 2029 GMT | `D9:9A:CA:78:46:42:D0:F3:5B:45:9E:B0:62:A3:9F:F4:BC:3D:20:83:33:8A:7D:5E:5C:16:C2:9F:5B:BD:D4:90` |
| `ac-valid-brasil-v12-c2224cdf.pem` | AC VALID V12 | May 21 23:36:06 2035 GMT | `C2:22:4C:DF:6A:64:B7:30:3F:FC:1B:2F:D7:6B:7A:77:9E:F1:C0:1A:80:C8:B8:37:65:E2:6B:B0:A1:05:C0:CD` |
| `ac-valid-brasil-v5-925862b2.pem` | AC VALID v5 | Mar  1 21:28:32 2029 GMT | `92:58:62:B2:BA:A6:7D:33:39:0F:E4:FF:7C:E6:F5:8C:42:52:01:AC:03:46:FB:9B:86:FE:59:D5:C2:C4:3A:F3` |
| `ac-valid-jus-codesigning-v5-b33c7791.pem` | Autoridade Certificadora da Justica v5 | Feb 20 13:52:19 2029 GMT | `B3:3C:77:91:CB:4C:F4:D2:87:E8:B9:D9:A7:0E:2E:22:9C:B8:11:4E:D7:94:F6:85:01:CF:44:11:65:80:F1:34` |
| `ac-valid-jus-ssl-v5-7d4b0e33.pem` | Autoridade Certificadora da Justica v5 | Feb 20 13:41:12 2029 GMT | `7D:4B:0E:33:B8:97:CB:B2:36:51:BA:AB:55:D4:DF:C7:5E:C8:F6:BB:2C:BC:28:4C:6C:35:FA:47:C4:DB:0B:66` |
| `ac-valid-jus-v5-9f4a9c50.pem` | Autoridade Certificadora da Justica v5 | Feb 20 13:23:00 2029 GMT | `9F:4A:9C:50:C1:68:DB:A3:E9:9B:99:09:AF:81:7C:A4:26:F1:65:AD:5D:A3:D6:6D:B4:26:53:BB:33:9C:7D:D6` |
| `ac-valid-jus-v6-37cc4f50.pem` | Autoridade Certificadora da Justica v6 | Oct 12 16:41:19 2037 GMT | `37:CC:4F:50:59:94:32:92:9D:E1:1C:5E:BD:B3:A1:54:B7:71:67:1E:D1:52:E5:39:37:95:88:80:55:3C:A8:27` |
| `ac-valid-plus-codesigning-39dce45e.pem` | AC VALID v5 | Mar  1 16:56:44 2029 GMT | `39:DC:E4:5E:E2:5F:45:94:BD:EB:A9:9E:45:E7:3D:F5:FF:80:C9:3F:E8:F2:25:69:D4:6D:95:AE:69:8C:50:E6` |
| `ac-valid-plus-ssl-69f391d3.pem` | AC VALID v5 | Mar  1 16:52:30 2029 GMT | `69:F3:91:D3:CA:D0:60:67:2F:E3:83:3B:AB:95:07:03:52:B1:EB:D5:3C:2A:4E:B6:19:0D:A3:B5:81:5F:AF:14` |
| `ac-valid-plus-timestamping-af9185da.pem` | AC VALID v5 | Mar  1 16:48:20 2029 GMT | `AF:91:85:DA:E9:14:DF:58:88:0D:F5:32:24:74:71:9A:50:1B:FF:27:7C:A0:24:FF:84:67:4F:F8:ED:89:F1:3A` |
| `ac-valid-plus-v5-138c1954.pem` | AC VALID v5 | Mar  1 21:46:00 2029 GMT | `13:8C:19:54:08:AA:BD:70:DA:F6:AF:D0:FE:75:FF:60:C2:79:36:33:F4:9E:A0:1B:C7:FB:B9:0B:87:5F:22:97` |
| `ac-valid-rfb-v5-a1646bcc.pem` | AC Secretaria da Receita Federal do Brasil v4 | Feb 20 18:06:38 2029 GMT | `A1:64:6B:CC:36:A7:F5:6C:7C:F5:1C:B0:46:EE:1A:EF:46:FC:62:A9:F2:C6:59:02:A5:1C:A5:C6:2D:A6:E8:9D` |
| `ac-valid-spb-v5-4a83edc8.pem` | AC VALID v5 | Mar  1 21:56:22 2029 GMT | `4A:83:ED:C8:34:6A:3D:C8:87:FD:ED:4E:B8:97:E0:6E:AD:2F:B1:69:FB:4D:0C:DF:0D:B5:6B:B8:2C:7B:5C:04` |
| `ac-valid-ssl-ev-ad960d6a.pem` | Autoridade Certificadora Raiz Brasileira v10 | Jul  1 12:00:59 2032 GMT | `AD:96:0D:6A:51:AF:58:E1:EC:09:EE:05:E6:DF:82:7A:77:18:37:9C:AB:F0:A5:52:9D:E4:B0:1C:12:29:08:C0` |
| `ac-valid-v12-c0b14b86.pem` | Autoridade Certificadora Raiz Brasileira v12 | Oct 22 12:00:24 2037 GMT | `C0:B1:4B:86:C5:C9:F3:27:6B:DC:E4:BC:8F:6D:F4:C4:48:C2:27:09:D7:EE:70:92:2E:BE:BD:D1:F7:08:95:A3` |
| `ac-valid-v5-408e1f56.pem` | Autoridade Certificadora Raiz Brasileira v5 | Mar  2 12:00:13 2029 GMT | `40:8E:1F:56:1F:96:4E:95:5F:33:8B:94:18:95:E5:20:D1:C7:5A:18:2C:91:63:FA:84:BA:94:BB:5C:3D:A6:E6` |
| `ac-validar-multipla-9fd456e4.pem` | AC SyngularID | Feb 25 23:59:59 2029 GMT | `9F:D4:56:E4:C6:17:04:7B:95:F5:7D:C7:FF:44:82:A0:55:0C:07:30:88:96:F7:B7:CA:46:A9:F4:B0:99:38:5F` |
| `autoridade-certificadora-alternative-88219fcb.pem` | Autoridade Certificadora SERPRO v4 | Feb 15 13:23:54 2029 GMT | `88:21:9F:CB:C3:93:9A:A0:A9:B3:F9:8E:67:EB:32:93:6E:CA:0F:0C:0D:0D:91:FB:CE:8A:04:8C:3F:B7:6E:16` |
| `autoridade-certificadora-brasil-certec-8340083c.pem` | Autoridade Certificadora SERPRO v4 | Feb 15 18:11:02 2029 GMT | `83:40:08:3C:2E:39:E6:DC:1D:B7:AE:C1:72:9C:35:68:D2:12:6A:17:86:F0:C1:C5:53:A8:93:AF:70:4B:3F:4F` |
| `autoridade-certificadora-da-justica-v5-a517e77e.pem` | Autoridade Certificadora Raiz Brasileira v5 | Mar  2 12:00:21 2029 GMT | `A5:17:E7:7E:9F:36:2C:6A:F1:20:CF:64:F1:30:D0:26:D8:06:4A:59:5E:DE:6C:0C:AA:3D:C0:85:59:B8:5F:56` |
| `autoridade-certificadora-da-justica-v6-080cdb1b.pem` | Autoridade Certificadora Raiz Brasileira v12 | Oct 22 12:00:24 2037 GMT | `08:0C:DB:1B:FC:8F:0E:64:D0:51:64:66:EE:5F:49:AE:83:DD:AB:92:3D:C3:00:1F:7E:50:8B:42:EA:34:AC:08` |
| `autoridade-certificadora-da-presidencia-da-republica-v5-98c4101a.pem` | Autoridade Certificadora Raiz Brasileira v5 | Mar  2 12:00:02 2029 GMT | `98:C4:10:1A:32:08:B5:97:12:65:5B:25:0B:52:0B:C2:B5:EC:FB:5C:96:4F:42:A4:73:D4:C3:82:1F:92:C5:A9` |
| `autoridade-certificadora-da-presidencia-da-republica-v6-e8433949.pem` | Autoridade Certificadora Raiz Brasileira v12 | Oct 22 12:00:24 2037 GMT | `E8:43:39:49:43:4F:AC:53:88:DC:75:B2:61:57:8C:A2:B5:24:C1:7A:35:E9:EF:82:A0:A4:76:97:63:1A:DA:76` |
| `autoridade-certificadora-de-defesa-d55ea4e2.pem` | Autoridade Certificadora Raiz Brasileira v5 | Mar  2 12:00:58 2029 GMT | `D5:5E:A4:E2:A2:F3:A1:28:68:A4:6B:6C:52:7F:5B:12:C9:82:05:7C:B6:5C:05:5A:34:81:04:5A:32:D4:52:67` |
| `autoridade-certificadora-digital-certy-dfc41f01.pem` | Autoridade Certificadora SERPRO v4 | Feb 15 13:41:50 2029 GMT | `DF:C4:1F:01:4F:87:24:6A:98:46:F3:B3:42:EE:AE:D2:1D:20:BF:11:BA:F2:F8:7A:81:D7:82:1A:38:CA:C8:FA` |
| `autoridade-certificadora-do-serpro-final-ssl-a6622651.pem` | Autoridade Certificadora SERPRO v4 | Feb 15 19:36:52 2029 GMT | `A6:62:26:51:19:E9:5E:01:B2:57:A5:AE:FA:C4:B8:E1:C0:97:25:D8:E5:90:81:B7:78:55:22:F3:3B:1A:15:0F` |
| `autoridade-certificadora-do-serpro-final-v5-d4e68bdb.pem` | Autoridade Certificadora SERPRO v4 | Feb 15 19:07:54 2029 GMT | `D4:E6:8B:DB:73:C0:FF:91:60:A8:DB:EC:97:1F:64:0A:7A:0F:71:14:51:00:A6:C6:C9:4B:18:75:77:AE:57:5F` |
| `autoridade-certificadora-do-serpro-final-v6-d97522fa.pem` | Autoridade Certificadora SERPRO v5 | Oct 11 13:51:18 2037 GMT | `D9:75:22:FA:42:2F:3C:24:DC:A6:D3:EE:FB:FB:17:AE:3A:38:C8:7C:04:0F:2F:6F:5A:A0:C0:7A:2A:84:31:E7` |
| `autoridade-certificadora-do-serpro-sslv1-08fc942d.pem` | Autoridade Certificadora Raiz Brasileira v10 | Jul  1 12:00:59 2032 GMT | `08:FC:94:2D:51:76:E5:68:AC:BE:F9:C5:95:F3:6A:20:DE:6A:CF:9E:A3:0C:6F:5F:CE:DD:48:21:6E:D5:B0:70` |
| `autoridade-certificadora-fecomercio-mg-rfb-dc606ccb.pem` | AC Secretaria da Receita Federal do Brasil v4 | Feb 21 18:43:16 2029 GMT | `DC:60:6C:CB:14:AC:AD:5B:AB:0A:01:37:E8:75:51:C4:AD:65:96:A6:2D:10:F3:13:8E:DB:4A:D2:9D:48:1B:94` |
| `autoridade-certificadora-idfederal-ade74944.pem` | Autoridade Certificadora SERPRO v4 | Feb 15 12:52:49 2029 GMT | `AD:E7:49:44:CB:0D:06:D4:66:D8:F0:D4:A1:BE:D8:E5:E9:62:AA:79:98:76:F6:3A:50:F5:AE:B8:84:90:48:3A` |
| `autoridade-certificadora-infocomex-9699d2c0.pem` | Autoridade Certificadora SERPRO v4 | Feb 15 13:00:01 2029 GMT | `96:99:D2:C0:33:65:C8:A1:CD:C0:C3:B4:20:B1:67:55:F2:A7:CF:D5:81:CA:77:67:F7:51:C9:F3:77:4D:3B:EA` |
| `autoridade-certificadora-infocomex-v2-b0dbbbd0.pem` | Autoridade Certificadora SERPRO v5 | Oct 12 13:05:02 2037 GMT | `B0:DB:BB:D0:0F:74:43:F5:20:2F:56:82:CC:6D:6C:60:F0:30:EE:E1:D5:47:94:EA:09:DB:FB:59:CA:32:2A:E2` |
| `autoridade-certificadora-invia-7143f26c.pem` | Autoridade Certificadora SERPRO v4 | Feb 15 17:55:29 2029 GMT | `71:43:F2:6C:9B:C7:83:DF:57:F4:1E:06:6D:0A:6B:80:51:16:66:CC:83:99:E4:ED:76:DC:2D:2A:95:22:F2:A8` |
| `autoridade-certificadora-nacional-34afd324.pem` | Autoridade Certificadora SERPRO v4 | Feb 15 14:30:58 2029 GMT | `34:AF:D3:24:C5:4C:54:A2:E9:4F:DA:CB:22:B5:2B:F4:43:0F:E0:04:11:BF:18:71:ED:81:A6:92:AD:A4:B7:73` |
| `autoridade-certificadora-primecert-fe7ae1ee.pem` | Autoridade Certificadora SERPRO v4 | Feb 15 13:14:21 2029 GMT | `FE:7A:E1:EE:F1:3E:8E:CF:01:F2:83:8A:FD:19:25:D1:C8:47:0A:10:59:4A:E7:F2:D3:52:A2:4F:54:8A:D7:A6` |
| `autoridade-certificadora-procerti-e78ba5c4.pem` | Autoridade Certificadora SERPRO v4 | Feb 15 13:55:38 2029 GMT | `E7:8B:A5:C4:0F:DF:78:41:5E:08:E8:BA:75:9B:5C:AC:B0:D0:FA:EE:B1:8E:7B:09:F9:B8:DF:52:8A:4C:73:E5` |
| `autoridade-certificadora-safe-id-brasil-f7641df1.pem` | Autoridade Certificadora SERPRO v4 | Feb 15 13:20:50 2029 GMT | `F7:64:1D:F1:51:20:AD:68:95:F9:34:30:D5:D7:A2:27:2D:CB:50:02:39:D5:E6:23:FE:C4:C2:69:22:15:F3:4F` |
| `autoridade-certificadora-sdi-8923c77b.pem` | Autoridade Certificadora SERPRO v4 | Feb 15 19:02:54 2029 GMT | `89:23:C7:7B:A2:86:6B:B1:74:80:FB:2A:03:5B:68:32:17:AB:FF:27:B7:F4:55:14:15:35:DB:AE:54:07:33:01` |
| `autoridade-certificadora-sdi-v2-a50b367e.pem` | Autoridade Certificadora SERPRO v5 | Oct 12 18:07:45 2037 GMT | `A5:0B:36:7E:D6:10:58:3C:92:2B:10:AA:2A:62:85:C5:89:8E:1A:61:F9:D0:BA:D3:60:36:8F:6F:A2:E6:A3:BD` |
| `autoridade-certificadora-sefazce-2bc067a8.pem` | Autoridade Certificadora SERPRO v4 | Feb 15 20:55:03 2029 GMT | `2B:C0:67:A8:8E:AE:74:5D:72:2E:43:29:D6:E3:FB:A6:BE:D3:D1:4D:D0:7E:EC:22:F9:A0:57:A3:34:B4:8F:71` |
| `autoridade-certificadora-serpro-v4-35330581.pem` | Autoridade Certificadora Raiz Brasileira v5 | Mar  2 12:00:42 2029 GMT | `35:33:05:81:E9:22:4B:72:CB:34:0F:A4:4B:8F:57:DA:79:AC:0A:3C:95:16:0C:BD:45:19:EC:C1:1B:AB:5C:12` |
| `autoridade-certificadora-serpro-v5-c5c6c559.pem` | Autoridade Certificadora Raiz Brasileira v12 | Oct 22 12:00:24 2037 GMT | `C5:C6:C5:59:E5:CF:DB:FE:6C:BC:3B:84:CE:64:DF:64:64:F9:C3:EA:FA:13:A8:FC:36:63:81:D4:D3:35:79:B4` |
| `autoridade-certificadora-serprorfbv5-b1e93a02.pem` | AC Secretaria da Receita Federal do Brasil v4 | Feb 20 19:07:19 2029 GMT | `B1:E9:3A:02:54:11:FE:D6:23:16:E9:99:53:D6:14:46:F1:BC:3C:20:5F:7D:8A:74:6C:4D:81:49:C2:49:59:AB` |
| `autoridade-certificadora-sirius-41b47929.pem` | Autoridade Certificadora SERPRO v5 | Oct 10 13:38:38 2037 GMT | `41:B4:79:29:4F:81:9F:58:38:36:70:82:58:1A:0D:66:E6:B6:7A:CF:65:21:45:89:10:FB:09:17:09:FF:46:C8` |
| `autoridade-certificadora-zapsign-69c9b9eb.pem` | Autoridade Certificadora SERPRO v5 | Oct 10 18:36:12 2037 GMT | `69:C9:B9:EB:11:FF:AF:A9:F3:62:6B:67:BB:55:89:A0:38:E2:C3:2B:4A:CE:B4:8D:27:6B:68:5C:E0:46:A3:FA` |
| `serasa-autoridade-certificadora-principal-v5-48e33502.pem` | Autoridade Certificadora Raiz Brasileira v5 | Mar  2 18:25:00 2029 GMT | `48:E3:35:02:C1:11:39:41:03:20:0A:6F:BB:7D:91:7B:C0:2B:9B:24:41:54:5A:23:0F:B0:B7:FD:37:85:DF:5E` |
| `serasa-cd-ssl-v5-f212b769.pem` | SERASA Autoridade Certificadora Principal v5 | Mar  2 18:25:00 2029 GMT | `F2:12:B7:69:5B:91:90:ED:1A:D9:92:3C:D4:05:AA:D4:39:D0:57:89:48:A4:F9:E5:88:EA:79:9B:E2:6D:DF:BD` |
| `serasa-certificadora-digital-v5-44d87346.pem` | SERASA Autoridade Certificadora Principal v5 | Mar  2 18:25:00 2029 GMT | `44:D8:73:46:D3:13:41:66:11:ED:55:D6:9D:17:56:A9:C7:F7:42:41:E7:4A:F3:D9:DD:44:07:26:E9:86:D7:C0` |
