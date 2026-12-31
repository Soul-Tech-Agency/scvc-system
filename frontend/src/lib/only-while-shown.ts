export function onlyWhileShown(style: HTMLStyleElement | null) {
  if (style) style.media = "";
  return () => {
    if (style) style.media = "not all";
  };
}
