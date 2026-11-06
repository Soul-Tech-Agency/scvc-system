# ICP-Brasil roots and ACs for old NF-e signatures (signature only)

ADR 0018 Erratum 2. These are the ICP-Brasil roots Raiz v1, v2, v3, v4, v6 and v7 (`roots/`), the ones not in `../icp-brasil/`: v1 (until 2021), v2 and v3 (until 2023) are expired; v4 (until 2035), v6 and v7 (until 2038) are in force but not RSA and the ACs issued under them (`acs/`). They let `shared_kernel::nfe` verify notes signed under those chains. Note: the S0b report and Erratum 2 described all six as expired; v4, v6 and v7 are not. Owner: the fiscal backend dev.

**Never a TLS anchor.** `crates/fiscal/build.rs` embeds this folder into the constants `SIGNATURE_ONLY_ROOTS` and `SIGNATURE_ONLY_INTERMEDIATES`, which only `fiscal::signature_anchors()` reads, to build `TrustAnchors` together with the current roots (`../icp-brasil/*.pem`) and their ACs (`../icp-brasil/acs/`). The SEFAZ client reads only `ROOTS` (`../icp-brasil/*.pem`). The test `signature_only_roots_are_not_tls_anchors` pins that the TLS set is exactly `../icp-brasil/*.pem`.

**No new trust rule.** Amendment 1, M7 requires every CA in the path, roots included, to be valid at `dhEmi`, so a root anchors only notes issued while it was valid. The kernel test `an_old_root_anchors_a_note_issued_while_it_was_valid_and_not_after` pins it: a root valid until 2021 gives `valid` for a 2019 note and `untrusted_chain` for a 2022 note. No revocation is checked (ADR 0018 Risk 2).

## Which old chains can actually verify

The verifier accepts certificate signatures `sha256WithRSAEncryption` and `sha512WithRSAEncryption` only (ADR 0018 Decision 2, step 9). This folder holds every old root as ruled, but:

| Root | Algorithm | ACs here | Verifiable today |
|---|---|---|---|
| Raiz v1 | sha1WithRSA, RSA 2048 | 39 | no: SHA-1 certificate signatures not accepted |
| Raiz v2 | sha512WithRSA, RSA 4096 | 79 | yes |
| Raiz v3 | ecdsa-with-SHA512, P-521 | 0 | no: algorithm not accepted |
| Raiz v4 | ecdsa-with-SHA512, 512-bit explicit-parameter curve | 0 | no: algorithm not accepted |
| Raiz v6 | Ed448 | 3 | no: algorithm not accepted |
| Raiz v7 | OID 1.3.6.1.4.1.44588.2.1 (not a registered signature algorithm) | 0 | no: algorithm not accepted |

So only the Raiz v2 tree (2010–2023) gives `valid`; notes under Raiz v1 (2008–2021, SHA-1) stay `untrusted_chain` (the confirm-to-keep path). Accepting SHA-1 certificate signatures for old chains is an Architect decision (follow-up in the S0b delta report), not taken here. v3 and v4 are ECDSA, v6 is Ed448 and v7 an unregistered-OID root; the bundle holds ACs only under v6 (3, Ed448) and none under v3, v4 or v7, so no NF-e signing chain under them is in the ITI files.

The first root ("Autoridade Certificadora Raiz Brasileira", 2001–2011) is not in Erratum 2's list and is not bundled.

## Provenance

Taken from the same ITI download as `../icp-brasil/acs/` (2026-11-05, see its README for the TLS chain used):

| URL | SHA-256 |
|---|---|
| <https://acraiz.icpbrasil.gov.br/credenciadas/CertificadosAC-ICP-Brasil/ACcompactado.zip> | `8617ea8c102c7c8e21f08e28b4ff836a4dbcdaa46fcb097c814c779c1833d910` |
| <https://acraiz.icpbrasil.gov.br/credenciadas/CertificadosAC-ICP-Brasil/ACcompactadox.zip> | `22da45a73673fcecbcbf7599a379208b1591365ff738fd81b8fe20c96eb3fa3f` |
| <https://acraiz.icpbrasil.gov.br/credenciadas/CertificadosAC-ICP-Brasil/hashsha512.txt> | `3fd2f74344648a56555fe63e03d1f829d70c7f53489f42a0138ffd5949bd2570` |
| <https://acraiz.icpbrasil.gov.br/credenciadas/CertificadosAC-ICP-Brasil/hashsha512x.txt> | `d3815d58906c716b4df4ce9df30ee5956959763170f8a0e52134980718e344be` |

Both ZIPs matched ITI's published SHA-512. Rule for `acs/`: every certificate from the two ZIPs that is not self-signed, does **not** chain to a current root, and chains (`openssl verify -no_check_time`) to one of the six roots here. Files are PEM, named `<common name>-<first 8 hex of the SHA-256>.pem`.

## How to update

As `../icp-brasil/acs/README.md`. If the user decides old history will not be imported, empty `roots/` and `acs/`; nothing else changes (Erratum 2).

## Roots (SHA-256 of the DER certificate)

| File | Not after | SHA-256 |
|---|---|---|
| `roots/ac-raiz-brasileira-v1.pem` | Jul 29 19:17:10 2021 GMT | `CB:D8:ED:38:D4:A2:D6:77:D4:53:D7:0D:D8:89:0A:F4:F6:37:4C:BA:62:99:94:3F:1A:B3:A6:93:6C:6F:D7:95` |
| `roots/ac-raiz-brasileira-v2.pem` | Jun 21 19:04:57 2023 GMT | `FB:47:D9:2A:99:09:FD:4F:A9:BE:C0:27:37:54:3E:1F:35:14:CE:D7:47:40:7A:8D:9C:FA:39:7B:09:15:06:7C` |
| `roots/ac-raiz-brasileira-v3.pem` | Jun 21 19:45:40 2023 GMT | `12:26:EB:F3:8A:F7:33:5F:FB:34:6D:E6:88:40:D5:65:2D:9B:E7:41:3A:65:B9:89:37:5E:DA:C6:A7:F1:61:72` |
| `roots/ac-raiz-brasileira-v4.pem` | Apr 23 23:59:58 2035 GMT | `F0:C1:5A:FD:25:8F:B6:74:E7:A9:6E:1A:50:FF:87:31:49:36:4B:9E:C7:0D:4D:93:C7:A9:F1:EB:60:60:D0:20` |
| `roots/ac-raiz-brasileira-v6.pem` | Dec 28 12:00:03 2038 GMT | `3B:DB:9B:50:93:52:F1:D3:D7:1C:2B:F6:4D:9A:38:A4:E6:CE:BD:A2:78:09:D7:7F:7A:C4:76:CB:DE:6E:31:4A` |
| `roots/ac-raiz-brasileira-v7.pem` | Dec 28 12:00:35 2038 GMT | `56:57:E7:05:80:EB:67:89:83:F3:ED:7D:FC:E0:91:D8:4C:AE:65:49:38:9A:47:FC:CD:A8:D0:E4:DC:2C:F5:76` |

## ACs (SHA-256 of the DER certificate)

| File | Root | Issuer | Not after | SHA-256 |
|---|---|---|---|---|
| `acs/ac-boa-vista-6d4812eb.pem` | v2 | Autoridade Certificadora Raiz Brasileira v2 | Jun 21 12:00:33 2023 GMT | `6D:48:12:EB:72:29:83:DF:94:23:39:3D:72:92:26:12:0E:93:EA:7B:1A:7C:C4:8B:C8:04:F6:1C:C0:44:9A:ED` |
| `acs/ac-boa-vista-certificadora-2c4b6c7c.pem` | v2 | AC BOA VISTA | Nov 29 22:12:24 2021 GMT | `2C:4B:6C:7C:81:1E:DD:D7:1A:B7:56:EE:55:70:B1:59:D2:C8:04:96:82:62:92:22:41:62:3E:35:AE:79:FF:E9` |
| `acs/ac-boa-vista-rfb-4a8c8abe.pem` | v2 | AC Secretaria da Receita Federal do Brasil v3 | Oct 11 17:26:39 2021 GMT | `4A:8C:8A:BE:D2:78:56:97:E5:52:A8:38:4B:36:59:EF:11:E2:62:0A:BD:B7:0B:74:53:BA:3C:31:AD:86:21:B8` |
| `acs/ac-br-rfb-g2-40ec34ce.pem` | v1 | AC Secretaria da Receita Federal do Brasil | Oct 30 19:51:44 2016 GMT | `40:EC:34:CE:B4:4A:06:55:E6:9A:1B:CE:FD:D0:DB:44:E7:76:83:80:B5:E7:22:C8:7E:7D:5E:78:85:D1:81:A4` |
| `acs/ac-br-rfb-g3-191c6129.pem` | v2 | AC Secretaria da Receita Federal do Brasil v3 | Dec 26 18:08:04 2019 GMT | `19:1C:61:29:19:79:B2:2E:CE:39:95:26:FC:52:77:40:2D:2E:BE:CE:AF:75:6F:D4:B0:E9:85:4E:D5:CA:90:09` |
| `acs/ac-cacb-rfb-8fb5ae7c.pem` | v2 | AC Secretaria da Receita Federal do Brasil v3 | Oct 11 14:38:43 2021 GMT | `8F:B5:AE:7C:29:49:35:F0:3E:55:5A:45:3B:03:CA:36:FA:0D:89:5D:0A:7F:85:3E:DD:56:5F:79:2A:D3:B4:95` |
| `acs/ac-caixa-jus-v1-2e9d05d7.pem` | v1 | Autoridade Certificadora da Justica v3 | Jan 14 12:59:34 2019 GMT | `2E:9D:05:D7:EE:EF:F2:56:74:12:ED:0F:FF:AB:29:B8:85:CD:2B:2C:8C:00:DA:20:60:DE:18:89:F8:2D:A3:37` |
| `acs/ac-caixa-jus-v2-6535bf55.pem` | v2 | Autoridade Certificadora da Justica v4 | Dec 28 13:03:21 2019 GMT | `65:35:BF:55:C3:F5:E5:34:1A:7E:D5:87:4B:40:E5:23:B4:78:56:F5:23:AF:7C:60:A3:87:E4:99:61:5A:40:B4` |
| `acs/ac-caixa-pf-1-v1-3dd69238.pem` | v1 | AC CAIXA v1 | Dec 31 19:55:20 2014 GMT | `3D:D6:92:38:1E:C9:A6:5A:70:41:FA:58:77:FE:C5:01:C0:F5:6B:B2:14:2D:AC:3C:29:0D:F7:7E:16:1A:02:B1` |
| `acs/ac-caixa-pf-1v2-53d7bde7.pem` | v2 | AC CAIXA v2 | Dec  2 12:16:53 2021 GMT | `53:D7:BD:E7:64:1E:B8:D9:AF:09:4E:88:87:16:C3:FF:C9:89:C6:89:90:FC:C2:26:F2:CC:D0:65:BD:33:99:FC` |
| `acs/ac-caixa-pf-v1-0f313eb9.pem` | v1 | AC CAIXA v1 | Dec 31 14:52:45 2014 GMT | `0F:31:3E:B9:10:D0:A3:02:92:61:4E:0E:D8:BC:BE:64:0F:26:37:71:AD:54:CF:99:56:DE:DE:94:67:C3:EE:C0` |
| `acs/ac-caixa-pf-v2-36fbea32.pem` | v2 | AC CAIXA v2 | Dec 21 13:52:58 2019 GMT | `36:FB:EA:32:05:52:2A:EC:99:3F:9F:53:7B:7D:14:26:9B:E0:C2:8A:CE:F5:D2:0B:60:C6:CE:3E:C1:C6:79:BF` |
| `acs/ac-caixa-pj-1-v1-3ef81a81.pem` | v1 | AC CAIXA v1 | Dec 31 20:01:10 2014 GMT | `3E:F8:1A:81:BA:5E:FC:81:72:E6:9E:8A:C2:C8:86:AD:D3:D2:93:0A:C2:B5:1A:28:85:17:F7:6A:A7:BC:02:FF` |
| `acs/ac-caixa-pj-1v2-1a2cf18a.pem` | v2 | AC CAIXA v2 | Dec  2 12:16:53 2021 GMT | `1A:2C:F1:8A:C0:1D:24:56:80:BF:7E:66:FF:3E:C3:E3:B1:FA:72:25:7B:A9:E9:D7:CE:1B:E1:3B:E5:E4:C2:23` |
| `acs/ac-caixa-pj-ssl-v2-af953e1a.pem` | v2 | AC CAIXA v2 | Mar 16 19:39:15 2020 GMT | `AF:95:3E:1A:CD:B9:55:AD:AD:DC:8E:EF:BA:68:AC:C5:C3:9F:3D:4D:4D:88:36:A4:F4:2A:B3:E7:A0:0B:AA:AD` |
| `acs/ac-caixa-pj-v1-fc689bbb.pem` | v1 | AC CAIXA v1 | Dec 31 14:56:29 2014 GMT | `FC:68:9B:BB:80:8A:DE:60:75:0B:75:51:2D:6C:DB:5F:A6:2D:A5:D1:D6:A8:91:33:9E:AA:1B:2C:BD:B8:10:7B` |
| `acs/ac-caixa-pj-v2-428db2b5.pem` | v2 | AC CAIXA v2 | Dec 21 13:55:36 2019 GMT | `42:8D:B2:B5:BA:DD:1F:24:6B:B6:58:75:B1:1D:C8:E1:FE:E7:EB:78:E7:BC:FB:47:F1:AA:EE:C9:3A:68:BB:70` |
| `acs/ac-caixa-spb-ce5988f4.pem` | v2 | AC CAIXA v2 | Dec  2 12:16:53 2021 GMT | `CE:59:88:F4:9D:36:7F:85:B2:40:D7:27:37:C3:C8:3A:80:CC:74:76:95:44:5D:DB:4F:1E:3B:A7:3A:C2:7E:71` |
| `acs/ac-caixa-v1-f93e5172.pem` | v1 | Autoridade Certificadora Raiz Brasileira v1 | Dec 31 23:59:59 2014 GMT | `F9:3E:51:72:08:15:6D:76:87:55:5C:6E:AB:FB:72:8C:81:46:72:E8:80:5C:46:24:22:22:1A:18:21:9B:87:11` |
| `acs/ac-caixa-v2-dddb6836.pem` | v2 | Autoridade Certificadora Raiz Brasileira v2 | Dec  2 12:16:53 2021 GMT | `DD:DB:68:36:53:A8:1A:56:3E:3F:F4:05:EC:D2:EE:6F:8E:1D:10:53:E5:B1:E0:7B:89:58:B0:7E:90:9C:71:F9` |
| `acs/ac-certisign-g3-a8071723.pem` | v1 | Autoridade Certificadora Raiz Brasileira v1 | Sep  2 19:56:38 2018 GMT | `A8:07:17:23:CE:26:7C:36:D8:1C:66:E4:24:6D:F9:09:A1:64:D4:D1:AE:A3:B1:7C:89:DB:26:30:99:64:CE:34` |
| `acs/ac-certisign-g6-87ff04ce.pem` | v2 | Autoridade Certificadora Raiz Brasileira v2 | Sep 20 18:51:40 2021 GMT | `87:FF:04:CE:B4:94:2F:F4:36:32:17:CA:CD:78:00:98:7F:A2:75:1D:80:81:AC:7E:FF:61:2F:71:84:D4:B5:05` |
| `acs/ac-certisign-jus-g2-f9eccd28.pem` | v1 | Autoridade Certificadora da Justica v3 | Jun 19 15:25:01 2017 GMT | `F9:EC:CD:28:5A:72:FE:25:AA:DE:07:91:23:7D:3E:33:66:CC:97:61:DC:6B:81:19:61:39:42:7D:B3:55:52:95` |
| `acs/ac-certisign-jus-g3-28bbed1f.pem` | v2 | Autoridade Certificadora da Justica v4 | Dec 23 13:03:23 2019 GMT | `28:BB:ED:1F:3A:76:60:5D:45:1F:04:61:B9:30:6E:7D:A7:43:C2:57:09:BA:74:75:92:2F:FE:AC:ED:C1:13:96` |
| `acs/ac-certisign-multipla-g3-811459b3.pem` | v1 | AC Certisign G3 | Sep  8 23:59:59 2016 GMT | `81:14:59:B3:0B:52:E4:BF:58:ED:15:87:39:37:FD:54:27:8B:41:DF:45:FF:06:6C:B6:5D:AD:B7:54:22:85:BE` |
| `acs/ac-certisign-multipla-g5-8da1c72c.pem` | v2 | AC Certisign G6 | Sep 22 23:59:59 2019 GMT | `8D:A1:C7:2C:6D:FF:8E:6B:5C:84:F1:B1:6A:66:E6:68:4C:CA:C6:FC:F5:8A:1E:98:03:84:54:B3:D6:6C:8D:15` |
| `acs/ac-certisign-multipla-g6-44349c70.pem` | v2 | AC Certisign G6 | Sep 19 23:59:59 2021 GMT | `44:34:9C:70:24:BF:2F:94:96:F4:2B:05:19:65:56:32:B7:00:3D:10:00:1D:12:BF:A2:4B:0A:7E:41:B8:6F:14` |
| `acs/ac-certisign-om-br-76376e7e.pem` | v6 | Instituto Nacional de Metrologia Qualidade e Tecnologia INMETRO | Nov 28 13:45:26 2038 GMT | `76:37:6E:7E:DD:C6:C7:5D:D4:24:8A:FF:7F:56:63:59:B0:EA:F1:B8:CA:A0:CF:9C:7C:86:07:72:BA:3C:47:FF` |
| `acs/ac-certisign-rfb-g3-68d93616.pem` | v1 | AC Secretaria da Receita Federal do Brasil | Oct 29 18:33:53 2016 GMT | `68:D9:36:16:41:92:BC:FD:58:A9:F7:A6:A9:CA:21:13:02:B1:A2:63:9C:F7:45:FC:DA:B0:94:A6:DB:CD:D5:26` |
| `acs/ac-certisign-rfb-g4-a927b0bb.pem` | v2 | AC Secretaria da Receita Federal do Brasil v3 | Dec 22 12:56:09 2019 GMT | `A9:27:B0:BB:EA:30:FC:16:43:BB:3A:42:67:0D:3A:35:9C:C8:79:FC:75:9D:25:24:74:70:D7:F4:0A:FB:FD:1D` |
| `acs/ac-certisign-spb-g3-0ea225c3.pem` | v1 | AC Certisign G3 | Sep  8 23:59:59 2016 GMT | `0E:A2:25:C3:45:A2:B3:2D:C3:17:30:70:8E:29:AD:04:7D:34:ED:E4:BF:3A:B8:A6:61:8F:76:26:76:D2:72:41` |
| `acs/ac-certisign-spb-g5-bc60159b.pem` | v2 | AC Certisign G6 | Sep 22 23:59:59 2019 GMT | `BC:60:15:9B:3F:BB:80:68:B8:5E:56:2E:F8:AD:B4:F1:E2:2D:28:55:11:7B:ED:D3:5E:82:FD:CB:05:80:EF:9B` |
| `acs/ac-certisign-tempo-g1-a21b5d84.pem` | v2 | AC Certisign G6 | Jul 25 23:59:59 2021 GMT | `A2:1B:5D:84:0E:29:45:25:B9:86:A1:E5:74:1F:C8:01:92:AC:EC:CA:BD:6D:01:96:C6:63:9B:4B:6A:EE:B3:3D` |
| `acs/ac-cndl-rfb-7b5bff0f.pem` | v2 | AC Secretaria da Receita Federal do Brasil v3 | Oct 11 17:08:20 2021 GMT | `7B:5B:FF:0F:A0:29:B9:DA:04:00:21:09:74:D8:3C:44:37:8D:50:A8:D6:AD:0F:99:DB:67:06:42:5A:46:FF:6B` |
| `acs/ac-cndl-rfb-v2-5abec3a6.pem` | v2 | AC Secretaria da Receita Federal do Brasil v3 | Oct 11 18:36:22 2021 GMT | `5A:BE:C3:A6:17:7F:CB:2F:1C:FE:70:28:B7:EA:A4:B0:21:47:D8:6E:06:87:9B:5D:9B:51:02:02:E1:AC:3D:97` |
| `acs/ac-digital-980636f0.pem` | v2 | AC SOLUTI | Jun 20 23:58:59 2023 GMT | `98:06:36:F0:5E:C9:26:25:72:03:41:47:28:95:C8:E6:A0:ED:4C:E6:EB:9C:AE:76:AF:12:32:BE:65:A8:C8:25` |
| `acs/ac-digitalsign-abc065c8.pem` | v2 | AC DIGITALSIGN ACP | Oct 17 15:23:02 2021 GMT | `AB:C0:65:C8:37:17:9D:E2:93:29:58:47:76:4B:9C:20:14:3F:9E:5F:43:CD:26:1B:63:F4:4C:4B:27:EA:D7:E8` |
| `acs/ac-digitalsign-acp-e9261248.pem` | v2 | Autoridade Certificadora Raiz Brasileira v2 | Jun 21 12:00:38 2023 GMT | `E9:26:12:48:84:9A:CA:EA:0C:B8:39:BA:21:23:41:87:F5:F1:50:49:7B:D9:41:7D:79:08:90:C2:70:69:5D:BF` |
| `acs/ac-digitalsign-rfb-83c2e39d.pem` | v2 | AC Secretaria da Receita Federal do Brasil v3 | Oct 11 16:49:10 2021 GMT | `83:C2:E3:9D:87:52:E5:12:6D:13:6C:35:4C:F4:93:C1:03:8B:A4:E1:34:FD:63:1C:1E:F7:30:5D:05:34:25:45` |
| `acs/ac-digitalsign-ssl-7485c764.pem` | v2 | AC DIGITALSIGN ACP | Jun 21 12:00:38 2023 GMT | `74:85:C7:64:53:A2:50:E0:CE:D1:4B:9C:DE:EB:0A:2B:FC:A8:FD:6E:B6:1D:B7:0A:6D:71:C3:B1:D4:8D:57:1B` |
| `acs/ac-doccloud-rfb-9e35a914.pem` | v2 | AC Secretaria da Receita Federal do Brasil v3 | Oct 11 17:22:15 2021 GMT | `9E:35:A9:14:A5:F9:40:67:63:41:1C:CC:44:2D:B2:D6:BB:19:93:42:1D:ED:49:E0:01:7A:73:42:E3:9C:E6:25` |
| `acs/ac-egba-multipla-940ed91d.pem` | v2 | AC Certisign G6 | Sep 19 23:59:59 2021 GMT | `94:0E:D9:1D:CF:ED:51:54:A8:AB:0F:61:71:BD:53:EF:D2:55:6A:2C:B6:7A:9A:3B:2F:D8:3A:A8:61:70:66:65` |
| `acs/ac-fenacon-certisign-rfb-g2-1b599513.pem` | v1 | AC Secretaria da Receita Federal do Brasil | Oct 29 18:52:55 2016 GMT | `1B:59:95:13:84:5D:53:6E:19:9E:B9:EA:6F:69:FE:6E:F4:15:F9:EF:3E:EE:AF:D2:07:AB:12:4B:3E:F8:41:B9` |
| `acs/ac-fenacon-certisign-rfb-g3-06e00a16.pem` | v2 | AC Secretaria da Receita Federal do Brasil v3 | Dec 22 13:29:54 2019 GMT | `06:E0:0A:16:E6:37:6D:43:F2:20:20:22:3E:A1:19:7E:B5:72:7F:DF:AE:5D:06:45:D9:FB:B8:AA:17:F3:82:81` |
| `acs/ac-imprensa-oficial-146638ed.pem` | v1 | AC Imprensa Oficial SP G2 | Oct 24 23:59:59 2018 GMT | `14:66:38:ED:A0:FE:8C:97:00:FB:B2:FD:D4:B4:B1:F7:FC:6D:2F:92:A3:F3:41:08:15:1B:F8:F1:FB:EE:F8:5A` |
| `acs/ac-imprensa-oficial-g2-4d21988b.pem` | v1 | AC Imprensa Oficial SP G2 | May 15 23:59:59 2019 GMT | `4D:21:98:8B:65:BD:BA:8B:58:64:6E:43:2C:E8:47:F7:5B:32:74:87:7F:20:89:D6:16:4F:BA:54:CF:DC:50:B6` |
| `acs/ac-imprensa-oficial-g3-079dfdae.pem` | v2 | AC Imprensa Oficial SP G3 | Dec 27 23:59:59 2019 GMT | `07:9D:FD:AE:B8:60:8D:81:EA:90:28:EA:91:F1:D2:A4:00:70:95:56:58:1A:49:E1:0D:ED:CC:CA:DA:A9:6B:98` |
| `acs/ac-imprensa-oficial-g4-4ee27b20.pem` | v2 | AC Imprensa Oficial SP G4 | Jan 16 17:30:48 2023 GMT | `4E:E2:7B:20:F0:A5:47:16:6D:9C:67:6F:96:F8:F1:7C:AF:0B:AB:E5:2B:C0:ED:80:AF:AC:5D:8F:E8:3A:65:E9` |
| `acs/ac-imprensa-oficial-sp-g2-a958f2da.pem` | v1 | Autoridade Certificadora Raiz Brasileira v1 | Nov  9 12:24:06 2019 GMT | `A9:58:F2:DA:4A:97:2F:63:07:22:58:19:72:8D:6B:6B:E4:92:E1:34:35:FB:34:64:24:66:D4:9D:99:70:38:E3` |
| `acs/ac-imprensa-oficial-sp-g3-396de03d.pem` | v2 | Autoridade Certificadora Raiz Brasileira v2 | Dec 21 12:54:11 2021 GMT | `39:6D:E0:3D:7B:4D:10:54:F6:B6:94:15:12:64:6D:9A:49:2A:A3:45:6F:A5:A5:69:4E:E7:C5:82:80:82:C1:01` |
| `acs/ac-imprensa-oficial-sp-g4-726c8c76.pem` | v2 | Autoridade Certificadora Raiz Brasileira v2 | Jun 21 13:01:08 2023 GMT | `72:6C:8C:76:3A:9C:04:D0:8B:12:4C:CC:7A:22:5E:21:FB:31:AF:E9:E4:D4:AB:47:DD:56:3E:B1:CC:48:F1:6B` |
| `acs/ac-imprensa-oficial-sp-rfb-g2-7a264ca9.pem` | v1 | AC Secretaria da Receita Federal do Brasil | Oct 29 17:14:43 2016 GMT | `7A:26:4C:A9:DD:25:4D:39:F0:D9:86:83:5D:35:91:C4:BD:BD:75:F0:E0:38:1C:DE:78:8E:48:7A:A4:B5:C4:80` |
| `acs/ac-imprensa-oficial-sp-rfb-g3-749ff5f8.pem` | v2 | AC Secretaria da Receita Federal do Brasil v3 | Dec 27 17:39:24 2019 GMT | `74:9F:F5:F8:85:D1:68:ED:6B:9D:AB:07:D9:CE:25:EF:0A:FB:06:46:4C:61:87:49:E5:AE:03:BE:BF:48:7E:B9` |
| `acs/ac-imprensa-oficial-sp-rfb-g4-88c6f00e.pem` | v2 | AC Secretaria da Receita Federal do Brasil v3 | Oct 11 17:09:45 2021 GMT | `88:C6:F0:0E:E2:84:4F:26:A2:17:E6:0B:6A:10:F7:89:F4:9C:CD:2D:0B:C1:5C:85:49:E2:14:27:70:E5:7D:77` |
| `acs/ac-imprensa-oficial-ssl-cd6412a8.pem` | v2 | AC Imprensa Oficial SP G4 | Jun 21 13:01:08 2023 GMT | `CD:64:12:A8:94:9A:42:CC:B1:58:9C:4E:20:FB:42:79:2B:EA:BE:BF:2B:AC:28:23:AE:A2:F5:72:9F:DF:57:5E` |
| `acs/ac-instituto-fenacon-6a24cbf5.pem` | v1 | AC Certisign G3 | Apr 28 23:59:59 2015 GMT | `6A:24:CB:F5:FC:6C:6A:EB:B4:9A:E1:C2:3A:14:AB:19:11:D2:F2:7C:1F:BE:E8:E5:1F:8D:9E:34:D7:86:C6:CB` |
| `acs/ac-instituto-fenacon-g2-d1b57ff8.pem` | v2 | AC Certisign G6 | Nov  6 23:59:59 2019 GMT | `D1:B5:7F:F8:6B:47:5E:8A:9C:46:55:9B:9A:8B:91:59:24:99:60:FB:3A:90:2C:33:FB:A9:E8:26:10:E0:6A:69` |
| `acs/ac-instituto-fenacon-rfb-c2c14284.pem` | v1 | AC Secretaria da Receita Federal do Brasil | Mar 31 14:00:49 2015 GMT | `C2:C1:42:84:6B:E4:EC:CD:E6:D3:E5:2D:7E:62:CA:95:F9:39:9B:7E:E7:E0:F2:B9:F7:EB:07:FE:6F:A1:82:0C` |
| `acs/ac-instituto-fenacon-rfb-g2-a5bc387d.pem` | v2 | AC Secretaria da Receita Federal do Brasil v3 | Dec 26 12:38:30 2019 GMT | `A5:BC:38:7D:27:0D:24:F1:6A:2B:05:96:CA:15:0D:C2:6C:31:A9:1A:54:6B:3A:C9:7C:CD:64:B8:6E:2D:AA:19` |
| `acs/ac-link-rfb-5afcaea9.pem` | v2 | AC Secretaria da Receita Federal do Brasil v3 | Oct 11 17:40:33 2021 GMT | `5A:FC:AE:A9:BF:2E:7C:34:72:5F:D7:DF:67:4A:3F:79:69:48:A1:B6:44:D2:9D:24:54:F5:55:9C:5B:05:8B:48` |
| `acs/ac-notarial-rfb-g2-7b30ecaa.pem` | v1 | AC Secretaria da Receita Federal do Brasil | Oct 30 19:57:51 2016 GMT | `7B:30:EC:AA:5B:DA:FA:C6:F0:D2:90:24:16:D7:B5:57:96:6F:44:33:40:DD:84:D6:6B:93:E8:75:95:E2:A7:B7` |
| `acs/ac-notarial-rfb-g3-b459773c.pem` | v2 | AC Secretaria da Receita Federal do Brasil v3 | Dec 26 18:37:53 2019 GMT | `B4:59:77:3C:78:A7:E5:9A:31:A5:AD:03:D8:8B:FA:C5:DF:0A:77:67:C0:F0:8D:C5:91:D6:78:5B:F5:2C:9B:9F` |
| `acs/ac-oab-4ff9bb18.pem` | v1 | AC Certisign G3 | Sep  8 23:59:59 2016 GMT | `4F:F9:BB:18:CD:32:07:EB:57:76:34:2A:4E:B4:E5:A5:1A:40:F1:1C:B3:0C:BF:38:4F:A8:7A:0B:7A:8A:89:E6` |
| `acs/ac-oab-g2-4c484663.pem` | v2 | AC Certisign G6 | Nov 15 23:59:59 2019 GMT | `4C:48:46:63:19:DE:64:DF:5C:79:51:C5:56:7D:A1:2A:92:F8:C8:ED:88:01:38:1C:E3:95:89:7C:DB:D5:85:C4` |
| `acs/ac-online-rfb-a5e81912.pem` | v2 | AC Secretaria da Receita Federal do Brasil v3 | Oct 11 18:11:38 2021 GMT | `A5:E8:19:12:FE:F7:59:27:A0:3C:A6:50:88:69:C1:07:74:C6:68:42:F5:EC:B5:5C:AF:51:61:D4:20:42:EE:F4` |
| `acs/ac-petrobras-g2-f7090936.pem` | v1 | AC Certisign G3 | Nov 20 23:59:59 2016 GMT | `F7:09:09:36:A9:0C:4A:CD:2F:1B:57:95:51:25:49:80:90:ED:AE:4D:4F:8D:4B:4E:98:54:78:ED:30:04:8F:EA` |
| `acs/ac-petrobras-g3-ac2320ff.pem` | v2 | AC Certisign G6 | Nov 27 23:59:59 2019 GMT | `AC:23:20:FF:E9:E9:21:0A:E8:CA:91:FD:3D:34:32:09:7C:13:74:C4:45:79:78:8C:C9:47:E1:C7:F4:B1:B3:A1` |
| `acs/ac-prodemge-g2-ba2ac6f7.pem` | v1 | AC Certisign G3 | Oct 29 23:59:59 2016 GMT | `BA:2A:C6:F7:25:70:F6:AB:2C:39:DE:76:DC:32:26:A3:27:AC:CF:F2:9A:7E:F1:F5:55:15:D6:20:19:2C:D9:64` |
| `acs/ac-prodemge-g3-7309fc28.pem` | v2 | AC Certisign G6 | Nov 23 23:59:59 2019 GMT | `73:09:FC:28:0A:B8:23:BC:A5:C3:71:C9:1F:E5:68:72:79:D4:B3:FF:87:69:22:FA:59:D1:D4:A6:84:D3:39:5F` |
| `acs/ac-prodemge-rfb-g2-7491b216.pem` | v1 | AC Secretaria da Receita Federal do Brasil | Oct 30 17:27:58 2016 GMT | `74:91:B2:16:7B:32:D3:FA:89:21:12:69:8B:18:5E:B9:18:B8:DC:49:6E:BB:31:98:0E:D8:74:64:9A:69:62:BC` |
| `acs/ac-prodemge-rfb-g3-3c18d12f.pem` | v2 | AC Secretaria da Receita Federal do Brasil v3 | Dec 27 13:40:12 2019 GMT | `3C:18:D1:2F:DA:F8:64:27:2C:17:EA:97:05:55:41:17:1A:55:85:22:D2:E0:17:69:77:41:7C:38:63:96:29:7D` |
| `acs/ac-prodest-rfb-v1-d324514d.pem` | v1 | AC Secretaria da Receita Federal do Brasil | Mar 19 12:59:47 2015 GMT | `D3:24:51:4D:F9:E3:91:4A:73:69:BC:73:47:D7:AB:27:C2:1E:3D:B3:71:61:74:2C:1C:E9:50:B0:AD:A6:73:0D` |
| `acs/ac-prodest-rfb-v2-5e50eba8.pem` | v2 | AC Secretaria da Receita Federal do Brasil v3 | Dec 20 12:16:22 2019 GMT | `5E:50:EB:A8:09:F7:79:97:E1:DD:51:B9:F2:C1:A5:A0:19:5C:16:02:3F:A3:E9:5A:C3:EC:CF:C4:10:75:88:58` |
| `acs/ac-safeweb-rfb-8909957e.pem` | v2 | AC Secretaria da Receita Federal do Brasil v3 | Oct 11 17:21:01 2021 GMT | `89:09:95:7E:14:3E:B8:9F:35:7F:C2:EA:7D:D6:FD:B4:D3:2E:A5:45:9B:01:D1:EE:12:BC:54:D8:24:2D:57:E6` |
| `acs/ac-secretaria-da-receita-federal-do-brasil-a4df119e.pem` | v1 | Autoridade Certificadora Raiz Brasileira v1 | Oct 24 12:39:46 2018 GMT | `A4:DF:11:9E:06:FB:35:FD:85:61:4C:2D:94:47:AC:AA:51:6B:CA:AA:F2:9C:5E:61:1C:1B:60:42:5B:7F:B3:7A` |
| `acs/ac-secretaria-da-receita-federal-do-brasil-v3-b123a861.pem` | v2 | Autoridade Certificadora Raiz Brasileira v2 | Oct 21 12:16:29 2021 GMT | `B1:23:A8:61:17:4F:40:C0:1E:50:D0:39:65:2E:64:F9:E3:4D:F9:F7:62:F3:68:91:98:7E:2A:B3:71:62:7E:F9` |
| `acs/ac-serasa-jus-v1-cc9b7114.pem` | v1 | Autoridade Certificadora da Justica v3 | Jun 19 14:10:54 2017 GMT | `CC:9B:71:14:E2:7F:48:6B:CD:1C:06:C5:0D:2A:A4:A6:A2:CE:FF:F1:9E:CC:A1:F7:22:4F:1C:B8:F9:9D:BE:24` |
| `acs/ac-serasa-jus-v2-a1f21c43.pem` | v2 | Autoridade Certificadora da Justica v4 | Dec 28 13:39:38 2019 GMT | `A1:F2:1C:43:AD:B6:B0:F3:56:BC:FA:1E:15:BC:5E:3D:6B:7D:54:B3:CE:4F:D1:43:66:AF:95:29:11:DC:41:17` |
| `acs/ac-serasa-rfb-v1-f3939a77.pem` | v1 | AC Secretaria da Receita Federal do Brasil | Oct 28 19:42:09 2016 GMT | `F3:93:9A:77:77:99:32:C9:31:75:A5:4A:6C:EE:A5:9F:3C:8B:06:39:3E:3A:1E:1F:3B:20:B8:69:79:98:76:A0` |
| `acs/ac-serasa-rfb-v2-498d3379.pem` | v2 | AC Secretaria da Receita Federal do Brasil v3 | Dec 16 13:39:42 2019 GMT | `49:8D:33:79:F3:9A:39:8A:FC:CA:53:6C:52:8F:91:A0:13:D0:A8:68:FE:AE:FF:A1:11:4E:C3:B6:93:82:49:F0` |
| `acs/ac-serpro-jus-v3-2b40de7d.pem` | v1 | Autoridade Certificadora da Justica v3 | Jun 19 12:57:45 2017 GMT | `2B:40:DE:7D:45:63:4C:BD:2F:21:90:B4:24:A6:2F:8B:88:82:AD:41:CD:EC:A8:DE:04:3D:01:18:D4:87:F7:38` |
| `acs/ac-serpro-jus-v4-1ea8c3e4.pem` | v2 | Autoridade Certificadora da Justica v4 | Dec 23 14:08:40 2019 GMT | `1E:A8:C3:E4:3E:F1:79:41:53:B9:F8:CF:BA:D5:AD:D9:A1:34:CF:EB:E0:CD:81:54:55:E7:6D:59:59:91:5C:97` |
| `acs/ac-sincor-g2-01989296.pem` | v1 | AC Certisign G3 | Oct 29 23:59:59 2016 GMT | `01:98:92:96:7C:0E:63:17:B4:2D:82:C5:46:8E:A3:D6:26:36:F6:BE:45:3C:1B:2D:A9:D5:09:44:E1:0E:EC:0C` |
| `acs/ac-sincor-g3-8f1fbcfb.pem` | v2 | AC Certisign G6 | Nov  6 23:59:59 2019 GMT | `8F:1F:BC:FB:95:E4:E2:95:E3:3B:95:E6:1E:EB:49:E4:EF:6F:DD:FA:3A:33:42:D1:92:E5:F0:F5:35:B8:A4:D5` |
| `acs/ac-sincor-rfb-g2-f5df6356.pem` | v1 | AC Secretaria da Receita Federal do Brasil | Oct 30 18:39:29 2016 GMT | `F5:DF:63:56:D2:A5:07:2C:8B:9B:29:FB:D7:91:E9:6D:C2:79:55:2E:FA:32:B5:45:BA:2C:08:E3:1E:18:64:AA` |
| `acs/ac-sincor-rfb-g4-e10aeeb3.pem` | v2 | AC Secretaria da Receita Federal do Brasil v3 | Jan 26 12:10:17 2020 GMT | `E1:0A:EE:B3:4B:C5:81:9D:A6:00:6E:BA:5C:58:75:56:09:34:10:B8:12:F7:BF:A3:AE:22:2E:EF:BC:06:A3:A2` |
| `acs/ac-sincor-rio-rfb-g1-f8a9e631.pem` | v2 | AC Secretaria da Receita Federal do Brasil v3 | Oct 11 18:19:59 2021 GMT | `F8:A9:E6:31:CD:2C:C0:0D:7E:C8:8B:A5:BD:EF:DF:C6:C9:5D:F2:14:6A:1A:83:70:AB:28:BA:28:08:7D:94:62` |
| `acs/ac-soluti-56305ece.pem` | v2 | Autoridade Certificadora Raiz Brasileira v2 | Jun 20 23:59:59 2023 GMT | `56:30:5E:CE:76:E0:A9:E1:23:54:2F:1A:BA:11:82:9F:C7:53:59:D9:36:8F:AD:24:65:3D:AE:30:B5:2F:72:ED` |
| `acs/ac-soluti-jus-v1-715afa09.pem` | v2 | Autoridade Certificadora da Justica v4 | Oct 22 13:28:35 2021 GMT | `71:5A:FA:09:CB:17:8C:B2:F7:61:FA:CC:F3:AC:60:C9:16:99:38:5E:A5:1F:9A:E0:3E:13:EB:3C:DE:2F:D7:2C` |
| `acs/ac-soluti-multipla-0c32a4ba.pem` | v2 | AC SOLUTI | Jun 20 23:58:59 2023 GMT | `0C:32:A4:BA:94:B9:EA:5F:B6:81:DD:3A:55:E6:CC:B1:03:AA:7F:8B:EF:5C:C8:E9:78:0A:2A:CD:E5:87:CB:1B` |
| `acs/ac-soluti-multipla-codesigning-44db4844.pem` | v2 | AC SOLUTI | Jun 20 23:58:59 2023 GMT | `44:DB:48:44:E8:65:8F:C0:4D:D3:4F:84:DE:C6:1D:AF:15:7F:06:BC:74:E1:8A:CF:CD:48:47:CA:A5:0B:91:04` |
| `acs/ac-soluti-multipla-ssl-c1a6e8a2.pem` | v2 | AC SOLUTI | Jun 20 23:58:59 2023 GMT | `C1:A6:E8:A2:C5:79:98:B5:00:E2:F0:DE:28:67:80:E8:79:C5:63:E4:54:1A:91:E6:2C:2C:B2:A7:29:A4:1E:72` |
| `acs/ac-soluti-multipla-timestamping-5301ed84.pem` | v2 | AC SOLUTI | Jun 20 23:58:59 2023 GMT | `53:01:ED:84:A1:15:BD:51:EF:18:87:26:34:30:35:E3:ED:78:9E:08:26:EE:75:C0:C9:A8:63:6E:B7:7D:F1:45` |
| `acs/ac-soluti-om-br-db186f61.pem` | v6 | Instituto Nacional de Metrologia Qualidade e Tecnologia INMETRO | Nov 28 13:36:53 2038 GMT | `DB:18:6F:61:6D:B0:F3:AC:8B:08:3F:82:1C:8D:28:13:68:2F:62:BB:DD:8F:50:39:A6:01:96:1F:51:2C:D7:2C` |
| `acs/ac-soluti-rfb-6adf7fe4.pem` | v2 | AC Secretaria da Receita Federal do Brasil v3 | Oct 11 13:34:11 2021 GMT | `6A:DF:7F:E4:F3:9B:70:88:95:73:BC:CE:8E:78:AC:CC:7F:1A:B3:1D:33:AD:BC:B4:63:61:84:6A:FC:A9:6E:94` |
| `acs/ac-valid-jus-v4-35675496.pem` | v2 | Autoridade Certificadora da Justica v4 | Oct 22 17:40:23 2021 GMT | `35:67:54:96:B7:5D:01:61:EF:CE:30:27:E0:DC:DE:40:77:7E:8F:93:10:C0:28:63:DC:EF:FF:56:83:D9:2A:65` |
| `acs/ac-valid-rfb-73cb610b.pem` | v2 | AC Secretaria da Receita Federal do Brasil v3 | Jul 23 18:14:06 2020 GMT | `73:CB:61:0B:CC:DC:C2:42:F6:5B:2E:AE:02:5B:AE:48:E8:04:24:2D:FA:2D:39:15:13:15:A1:77:AD:34:22:F5` |
| `acs/autoridade-certificadora-da-casa-da-moeda-do-brasil-f80ce13f.pem` | v1 | Autoridade Certificadora Raiz Brasileira v1 | Feb  3 18:46:18 2020 GMT | `F8:0C:E1:3F:00:3D:46:C4:EA:6E:4E:BA:79:9D:23:DD:25:0B:21:02:5F:97:CF:72:B5:41:E9:A3:19:C2:85:C9` |
| `acs/autoridade-certificadora-da-casa-da-moeda-do-brasil-v2-d35c3a1c.pem` | v2 | Autoridade Certificadora Raiz Brasileira v2 | Dec 28 13:24:47 2021 GMT | `D3:5C:3A:1C:B4:FA:26:3C:48:42:C7:D6:90:7A:EF:73:FB:86:04:AA:A0:BF:97:8D:E7:7B:C9:81:D1:38:8E:5E` |
| `acs/autoridade-certificadora-da-casa-da-moeda-do-brasil-v3-1dc0df5a.pem` | v2 | Autoridade Certificadora Raiz Brasileira v2 | Oct 16 18:41:34 2022 GMT | `1D:C0:DF:5A:9E:6A:7A:76:EC:01:58:3C:33:7A:77:44:74:CD:8D:38:10:F2:C1:B7:65:3B:76:46:10:EB:B8:BA` |
| `acs/autoridade-certificadora-da-justica-v3-01d3a878.pem` | v1 | Autoridade Certificadora Raiz Brasileira v1 | Jun 12 19:20:33 2019 GMT | `01:D3:A8:78:E5:60:89:ED:0C:A6:8B:8F:D7:5B:BD:AF:CC:30:CB:DF:60:86:C4:1B:DB:70:39:71:23:45:48:F0` |
| `acs/autoridade-certificadora-da-justica-v4-6748e76d.pem` | v2 | Autoridade Certificadora Raiz Brasileira v2 | Nov 22 17:15:01 2021 GMT | `67:48:E7:6D:43:0B:E8:49:9F:B0:0F:41:4F:2C:6C:E9:D9:32:76:C5:D4:7D:9C:C3:34:DE:E8:84:10:0A:D2:1E` |
| `acs/autoridade-certificadora-da-presidencia-da-republica-v2-529f86c8.pem` | v1 | Autoridade Certificadora Raiz Brasileira v1 | Oct 13 18:48:17 2018 GMT | `52:9F:86:C8:8F:A0:FB:E4:89:6A:96:DD:84:FB:7E:D2:CC:13:5A:AA:DC:CD:56:74:EF:B6:1C:C7:C2:AC:29:AD` |
| `acs/autoridade-certificadora-da-presidencia-da-republica-v3-70dbebc7.pem` | v2 | Autoridade Certificadora Raiz Brasileira v2 | Nov 22 17:26:47 2021 GMT | `70:DB:EB:C7:7A:52:95:C7:E3:40:09:02:5F:1B:74:02:11:DD:CC:9E:1A:0C:0F:FA:34:89:55:7C:DE:41:24:63` |
| `acs/autoridade-certificadora-da-presidencia-da-republica-v4-fc4f9981.pem` | v2 | Autoridade Certificadora Raiz Brasileira v2 | Jun 21 12:00:23 2023 GMT | `FC:4F:99:81:DA:68:73:E9:BE:67:FA:34:4F:E0:0D:03:DE:C8:BF:9C:4E:83:D9:DD:27:12:A0:F8:74:D6:B9:B4` |
| `acs/autoridade-certificadora-do-proderj-aecde533.pem` | v1 | Autoridade Certificadora SERPRO v2 | May 18 12:56:39 2017 GMT | `AE:CD:E5:33:60:E6:07:B3:6C:8F:A5:09:E2:0D:74:20:C9:6E:92:5E:60:3C:3F:4A:CF:25:ED:ED:7A:EA:CF:FD` |
| `acs/autoridade-certificadora-do-proderj-v2-496906ea.pem` | v2 | Autoridade Certificadora SERPRO v3 | Dec 22 14:18:56 2019 GMT | `49:69:06:EA:57:58:C6:AF:49:F6:28:D9:F3:A8:E3:BE:15:62:2E:24:85:E1:43:DE:1D:B5:08:D3:D7:CC:02:C6` |
| `acs/autoridade-certificadora-do-serpro-final-v2-ac985bd3.pem` | v1 | Autoridade Certificadora SERPRO v2 | Mar 12 15:34:26 2016 GMT | `AC:98:5B:D3:3A:DE:D9:59:F1:E3:08:95:E3:2D:01:E0:B3:A2:EF:71:5E:E6:F2:73:EF:B1:F1:16:3B:F8:BA:A2` |
| `acs/autoridade-certificadora-do-serpro-final-v3-4648de6b.pem` | v2 | Autoridade Certificadora SERPRO v3 | Nov 16 13:37:27 2019 GMT | `46:48:DE:6B:38:29:99:F7:A3:19:21:E6:61:2F:3A:4F:36:2F:ED:88:74:5C:4B:93:96:E6:29:CB:A4:14:63:A0` |
| `acs/autoridade-certificadora-do-serpro-final-v4-a890c4ee.pem` | v2 | Autoridade Certificadora SERPRO v3 | Oct  8 19:34:31 2021 GMT | `A8:90:C4:EE:24:B1:25:59:79:4B:1C:29:FA:BF:5B:30:94:A6:EA:FE:A5:8A:96:5D:44:6B:AF:F5:CC:24:2F:F4` |
| `acs/autoridade-certificadora-do-serprorfb-1b38505b.pem` | v1 | AC Secretaria da Receita Federal do Brasil | Nov  8 12:34:38 2016 GMT | `1B:38:50:5B:CA:60:55:E0:A2:E5:9C:0E:33:84:61:7E:71:F0:7E:B7:88:D8:1E:44:6A:66:7C:03:86:58:E1:D5` |
| `acs/autoridade-certificadora-do-serprorfb-ssl-31f0451d.pem` | v2 | AC Secretaria da Receita Federal do Brasil v3 | Oct 10 19:05:08 2021 GMT | `31:F0:45:1D:3E:9D:84:A9:5E:D8:95:68:57:66:96:3A:18:5E:62:7D:9C:F8:A6:D0:50:8C:26:F9:DF:1D:FA:2F` |
| `acs/autoridade-certificadora-serpro-v2-68c184ae.pem` | v1 | Autoridade Certificadora Raiz Brasileira v1 | Feb 18 19:03:28 2019 GMT | `68:C1:84:AE:39:0B:58:95:FB:36:57:B6:E2:E1:68:5C:7F:42:8A:58:A1:97:15:09:CC:A7:3F:4D:3D:A8:C9:CF` |
| `acs/autoridade-certificadora-serpro-v3-35e191b6.pem` | v2 | Autoridade Certificadora Raiz Brasileira v2 | Oct 21 12:02:47 2021 GMT | `35:E1:91:B6:DC:B8:A8:55:46:2B:55:56:A8:D4:A9:AD:EF:03:21:59:5D:B7:7D:6B:54:FF:56:8E:B4:2A:D4:1A` |
| `acs/autoridade-certificadora-serprorfb-v3-969fba78.pem` | v2 | AC Secretaria da Receita Federal do Brasil v3 | Dec 13 16:58:21 2019 GMT | `96:9F:BA:78:28:93:81:5E:D9:BA:FC:D5:7F:CA:03:0B:C7:23:E1:F4:44:13:E9:87:F2:CD:3D:78:B9:40:19:77` |
| `acs/autoridade-certificadora-serprorfbv4-83b66481.pem` | v2 | AC Secretaria da Receita Federal do Brasil v3 | Oct 11 18:38:36 2021 GMT | `83:B6:64:81:14:62:D2:7C:1A:4E:ED:B7:15:5A:82:77:80:5C:80:E3:4F:DC:D9:99:D3:D8:D6:1C:AF:F8:42:03` |
| `acs/instituto-nacional-de-metrologia-qualidade-e-tecnologia-inmetro-2f4dbb50.pem` | v6 | Autoridade Certificadora Raiz Brasileira v6 | Dec 28 12:00:03 2038 GMT | `2F:4D:BB:50:F0:CE:A0:0D:CB:4C:D6:BB:95:8F:DD:DD:66:9C:13:EC:04:EB:F1:19:DE:B7:D8:44:8C:4B:BC:6F` |
| `acs/serasa-autoridade-certificadora-principal-v1-70629d59.pem` | v1 | Autoridade Certificadora Raiz Brasileira v1 | Jul 31 18:44:55 2018 GMT | `70:62:9D:59:C3:14:F3:E2:C4:1F:A7:5B:EF:EE:5F:76:33:3F:AA:44:6E:EF:61:B8:34:1D:AC:D1:C8:4C:BD:51` |
| `acs/serasa-autoridade-certificadora-principal-v2-882696f1.pem` | v2 | Autoridade Certificadora Raiz Brasileira v2 | Sep 20 19:08:05 2021 GMT | `88:26:96:F1:4C:E1:77:DA:5D:CB:23:8B:01:0F:05:BC:96:2D:B7:F8:0E:0D:F5:4C:0A:05:2E:44:AF:8E:BD:21` |
| `acs/serasa-autoridade-certificadora-v2-4b9846f5.pem` | v2 | SERASA Autoridade Certificadora Principal v2 | Oct  5 18:15:06 2019 GMT | `4B:98:46:F5:DF:38:57:1E:9C:B3:45:CE:F0:06:28:33:B9:A1:86:C8:D4:52:44:1D:E7:5E:AB:12:74:95:69:7C` |
| `acs/serasa-certificadora-digital-v2-0c3aebc7.pem` | v2 | SERASA Autoridade Certificadora Principal v2 | Oct 13 15:31:15 2019 GMT | `0C:3A:EB:C7:7F:6D:07:A2:C2:F5:72:CC:64:4F:4C:DD:EE:EC:43:BA:29:95:BE:DA:79:69:AE:96:34:3A:86:B4` |
