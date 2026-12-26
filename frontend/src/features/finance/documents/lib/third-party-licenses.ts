export const LICENSES_PAGE_TITLE = "Licenças de terceiros";
export const HEIC_LICENSE_LINK_LABEL = "Licenças do conversor HEIC";
export const HEIC_CONVERTER_FILE = "/vendor/heic-to/1.6.7/heic-to.js";
export const HEIC_CONVERTER_SOURCE_PATH = "public/vendor/heic-to/1.6.7/heic-to.js";
export const HEIC_NOTICE_FILE = "/licenses/heic-to.txt";
export const LGPL_FILE = "/licenses/lgpl-3.0.txt";
export const GPL_FILE = "/licenses/gpl-3.0.txt";

export type ThirdPartyComponent = {
  name: string;
  version: string;
  role: string;
  license: string;
  credits: readonly string[];
  source: string;
};

export const HEIC_COMPONENTS: readonly ThirdPartyComponent[] = [
  {
    name: "heic-to",
    version: "1.6.7",
    role: "Converte fotos HEIC/HEIF em JPEG no navegador.",
    license: "LGPL-3.0-or-later",
    credits: ["Hopper Gee"],
    source: "https://github.com/hoppergee/heic-to/tree/v1.6.7",
  },
  {
    name: "libheif",
    version: "1.23.7",
    role: "Lê o arquivo HEIF. Vem compilada para JavaScript dentro do heic-to.",
    license: "LGPL-3.0-or-later",
    credits: ["Copyright (c) 2017-2020 Struktur AG", "Copyright (c) 2017-2026 Dirk Farin"],
    source: "https://github.com/strukturag/libheif/tree/v1.23.7",
  },
  {
    name: "libde265",
    version: "1.0.16",
    role: "Decodifica a imagem HEVC da foto. Vem compilada para JavaScript dentro do heic-to.",
    license: "LGPL-3.0-or-later",
    credits: ["Copyright (c) 2013-2014 Struktur AG", "Copyright (c) 2013-2024 Dirk Farin"],
    source: "https://github.com/strukturag/libde265/tree/v1.0.16",
  },
];

export const DOCUMENT_FONT_LICENSES: readonly { name: string; role: string; license: string; file: string; source: string }[] = [
  {
    name: "DejaVu Sans 2.37",
    role: "Fonte dos documentos impressos.",
    license: "Bitstream Vera e Arev Fonts",
    file: "/licenses/dejavu-fonts.txt",
    source: "https://dejavu-fonts.github.io/",
  },
  {
    name: "Liberation Sans e Liberation Serif",
    role: "Fontes dos documentos impressos.",
    license: "SIL Open Font License 1.1",
    file: "/licenses/liberation-fonts.txt",
    source: "https://github.com/liberationfonts/liberation-fonts",
  },
];
