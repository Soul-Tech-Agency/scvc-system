import { readFileSync } from "node:fs";

import { OPS, getDocument } from "pdfjs-dist/legacy/build/pdf.mjs";

const times = ([a, b, c, d, e, f], [g, h, i, j, k, l]) => [a * g + c * h, b * g + d * h, a * i + c * j, b * i + d * j, a * k + c * l + e, b * k + d * l + f];

function linesOf(items, height) {
  const lines = [];
  for (const { str, transform } of items) {
    if (str.trim() === "") continue;
    const y = height - transform[5];
    const line = lines.find((each) => Math.abs(each.y - y) < 0.2);
    if (line) line.parts.push([transform[4], str]);
    else lines.push({ y, parts: [[transform[4], str]] });
  }
  return lines
    .sort((one, other) => one.y - other.y)
    .map(({ y, parts }) => {
      parts.sort((one, other) => one[0] - other[0]);
      return { y, x: parts[0][0], text: parts.map((part) => part[1]).join("") };
    });
}

function imagesOf({ fnArray, argsArray }, height) {
  const images = [];
  const stack = [];
  let matrix = [1, 0, 0, 1, 0, 0];
  fnArray.forEach((operation, index) => {
    const args = argsArray[index];
    if (operation === OPS.save) stack.push(matrix);
    else if (operation === OPS.restore) matrix = stack.pop() ?? matrix;
    else if (operation === OPS.transform) matrix = times(matrix, args);
    else if (operation === OPS.paintFormXObjectBegin) {
      stack.push(matrix);
      if (args[0]) matrix = times(matrix, args[0]);
    } else if (operation === OPS.paintFormXObjectEnd) matrix = stack.pop() ?? matrix;
    else if (operation === OPS.paintImageXObject || operation === OPS.paintInlineImageXObject) {
      const [a, , , d, e, f] = matrix;
      images.push({ x: Math.min(e, e + a), top: height - Math.max(f, f + d), width: Math.abs(a), height: Math.abs(d) });
    }
  });
  return images;
}

const pdf = await getDocument({ data: new Uint8Array(readFileSync(process.argv[2])), verbosity: 0 }).promise;
const pages = [];
for (let number = 1; number <= pdf.numPages; number += 1) {
  const page = await pdf.getPage(number);
  const height = page.view[3];
  pages.push({ lines: linesOf((await page.getTextContent()).items, height), images: imagesOf(await page.getOperatorList(), height) });
}
process.stdout.write(JSON.stringify(pages));
